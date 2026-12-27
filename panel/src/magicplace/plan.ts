// What an install does, step by step (docs/plans/app-windows.md, stage 2): the package, what comes with it (a word of a
// character, the apps of a set), the character answering in the home, its own voice on the computer, the app starting.
// Every step first looks whether it is done already, so a stopped install goes on from where it stood. The steps know
// nothing of windows: runs.ts runs them, the app's page, its card and the pill show how they go.

import { CatalogEntry, CharacterView, CharacterVoice, HomeVoice, HomeVoicePlan, InstallApi, WITHOUT_VOICE, api as home, can, installApi, isTight, problemOf } from '../api';
import { tr } from '../i18n';
import { syncThemes } from '../plugins/loader';
import { listenTo } from '../screens/call-words';
import { busRights, canManage, isBlocked, isInstalled } from '../screens/catalog';
import { setTheme } from '../shell/theme';
import { defaultEngine, fitsDisk, noRoom, planGb, usableEngines, voiceFits } from '../ui/voice-plan';
import { asksOwner } from '../voice/pending-voice';
import { onComputer } from '../voice-input';
import { type CalledBy, calledBy, wordOf } from './called';

export type StepState = 'wait' | 'run' | 'done' | 'fail' | 'skip' | 'later';

/** The three parts of a character: its page shows how each of them goes. */
export type CharacterPart = 'character' | 'voice' | 'word';

export interface Step {
    key: string;
    /** What is done now, a sentence: «Скачиваю голос». */
    title: string;
    state: StepState;
    /** How far it is («1,2 из 4 ГБ») or how it ended. */
    note?: string;
    /** Its own percent, when it has one. */
    percent?: number;
    /** How long it usually takes, seconds: its share of the whole (progress.ts). */
    seconds: number;
    /** When it began. */
    since?: number;
    part?: CharacterPart;
    /** What it put in asks for its access at its first start: outside the home the «yes» does not go with the install. */
    rightsLater?: boolean;
}

/** What a step came to: its state and a word about it. `told`: what is left to come has a pill of its own already. */
export type Outcome = { state: Exclude<StepState, 'wait' | 'run'>; note?: string; rightsLater?: boolean; told?: boolean };

type Show = (note: string | undefined, percent?: number) => void;

export interface StepPlan {
    key: string;
    title: string;
    seconds: number;
    part?: CharacterPart;
    run: (show: Show) => Promise<Outcome>;
}

/** What a person left on and off on a character's page: its own voice, its word; and the manner it is chosen with. */
export interface CharacterChoice {
    /** null: its own voice cannot be had here, so there was nothing to leave out. */
    voice: boolean | null;
    word: boolean;
    tones?: Record<string, number>;
}

export const EVERYTHING: CharacterChoice = { voice: true, word: true };

const sleep = (ms: number) => new Promise((resolve) => window.setTimeout(resolve, ms));

/**
 * The computer's voice takes long (a model of hundreds of megabytes) or never comes (no model for this character
 * there): the run waits a minute and a half and holds nobody longer, the voice catches up by itself.
 */
const VOICE_WAIT_MS = 90 * 1000;
const APP_WAIT_MS = 90 * 1000;
/** A model on its way is waited for while it moves; standing still for this long, it catches up by itself too. */
const STILL_MS = 120 * 1000;

/** How fast a download is taken to go, megabytes a second: only the shares of the steps hang on it. */
const MB_A_SECOND = 5;

/** A download worth a word before the press, megabytes. */
export const BIG_MB = 10;

/** This hub is a speaker, or the page is about the speaker at the home's centre. */
export const atSpeaker = (station?: string): boolean => !!station || !onComputer();

/** A name for people, without the mark in brackets: «Джарвис (демо)» → «Джарвис». */
export const plainName = (title: string): string => title.replace(/\s*\([^)]*\)\s*$/, '').trim() || title;

export const runsCode = (entry: Pick<CatalogEntry, 'kind'>): boolean => entry.kind === 'app' || entry.kind === 'plugin';

/** What a package downloads while it installs, megabytes: its own files and what it brings with it (Node). */
export const downloadMb = (entry: Pick<CatalogEntry, 'sizeMb' | 'downloads'>): number =>
    (entry.sizeMb ?? 0) + (entry.downloads ?? []).filter((download) => download.when === 'install').reduce((sum, download) => sum + download.mb, 0);

/** What it will download by itself later, the first time it is used. */
export const laterMb = (entry: Pick<CatalogEntry, 'downloads'>): number =>
    (entry.downloads ?? []).filter((download) => download.when === 'first-use').reduce((sum, download) => sum + download.mb, 0);

/**
 * A set's app as its install sees it (docs/plans/connections.md, §4, decision 9): it installs, the home has it
 * («Уже стоит»), it does not fit this home (with its reason), none of this home's catalogs has it, or only the admin
 * installs apps.
 */
export interface SetApp {
    id: string;
    title: string;
    entry?: CatalogEntry;
    state: 'install' | 'there' | 'noFit' | 'missing' | 'admin';
}

/** The apps a set names, each once: the set's own list, not `companions`. `only`: just these (an added set's new ones). */
export function setAppsOf(entry: CatalogEntry, all: CatalogEntry[], only?: string[]): SetApp[] {
    if (entry.kind !== 'set') return [];
    const ids = [...new Set(entry.set?.apps ?? [])].filter((id) => !only || only.includes(id));
    return ids.map((id): SetApp => {
        const item = all.find((one) => one.id === id);
        if (!item) return { id, title: id, state: 'missing' };
        if (isInstalled(item)) return { id, title: item.title, entry: item, state: 'there' };
        if (isBlocked(item) || item.state !== 'available') return { id, title: item.title, entry: item, state: 'noFit' };
        return { id, title: item.title, entry: item, state: canManage(item.kind) ? 'install' : 'admin' };
    });
}

/** Why a set's app is not installed with it, in the set's words. */
export function setAppNote(app: SetApp): string {
    const t = tr.sets;
    if (app.state === 'there') return t.appThere;
    if (app.state === 'missing') return t.appMissing;
    if (app.state === 'admin') return t.appAdmin;
    return [t.appNoFit, app.entry?.reason].filter(Boolean).join(': ');
}

/**
 * Every package an install brings, in order: the package itself and its pairs that are here or can be put in. A calling
 * word comes alone: its character brings the word, not the other way round, and the word's page says whose it is.
 */
export function partsOf(entry: CatalogEntry, all: CatalogEntry[], called: CalledBy | null, only?: string[]): CatalogEntry[] {
    if (wordOf(entry)) return [entry];
    if (entry.kind === 'set')
        return [
            entry,
            ...setAppsOf(entry, all, only)
                .filter((app) => app.state === 'install')
                .map((app) => app.entry as CatalogEntry),
        ];
    const pairs = (entry.companions ?? [])
        .map((pair) => all.find((item) => item.id === pair.id))
        .filter((item): item is CatalogEntry => !!item && (isInstalled(item) || item.state === 'available'));
    // The app that hears its word comes with it.
    const app = called && !pairs.includes(called.app) && (isInstalled(called.app) || called.app.state === 'available') ? [called.app] : [];
    return [entry, ...pairs, ...app];
}

/** What an install needs to know before it starts, read from the hub it goes to. */
export interface Prepared {
    /** The entry as the catalog has it now. */
    entry: CatalogEntry;
    all: CatalogEntry[];
    parts: CatalogEntry[];
    /** A set's apps that are not installed with it, each with its reason. */
    skipped: SetApp[];
    /** How a character's voice would go on the home's computer; null: no computer with a voice, or an older hub. */
    voice: HomeVoicePlan | null;
    /** How a character is called; null: not a character, or nothing in this home's catalogs hears words. */
    called: CalledBy | null;
}

/** The same out of a catalog and a voice's plan that are read already. */
export function preparedFrom(entry: CatalogEntry, all: CatalogEntry[], voice: HomeVoicePlan | null, station?: string, only?: string[]): Prepared {
    const fresh = all.find((item) => item.id === entry.id) ?? entry;
    const called = fresh.kind === 'character' ? calledBy(fresh, all, atSpeaker(station)) : null;
    return {
        entry: fresh,
        all,
        parts: partsOf(fresh, all, called, only),
        skipped: setAppsOf(fresh, all, only).filter((app) => app.state !== 'install'),
        voice,
        called,
    };
}

/**
 * How a character's voice would go on the computer that gives the home its voice, and whose voice speaks now. A hub on a
 * computer speaks by itself: another computer's plan is nothing to it.
 */
export async function voiceOfHome(api: InstallApi, of: { character?: string; package?: string }): Promise<{ plan: HomeVoicePlan | null; home: HomeVoice | null }> {
    const [plan, now] = await Promise.all([api.homeVoicePlan(of).catch(() => null), api.homeVoice().catch(() => null)]);
    // A plan with no Turbo in it is the hub's own: that one stands.
    return { plan: plan?.turbo && now?.offered === false ? { ...plan, turbo: null, plan: null } : plan, home: now };
}

/** Reads the catalog and, for a character, its voice's plan. A catalog that did not answer leaves the entry as given. */
export async function prepare(entry: CatalogEntry, station?: string, only?: string[]): Promise<Prepared> {
    const api = installApi(station);
    const [all, voice] = await Promise.all([
        api
            .packagesCatalog()
            .then((view) => view.packages)
            .catch((): CatalogEntry[] => []),
        entry.kind === 'character' ? voiceOfHome(api, { package: entry.id }).then((voice) => voice.plan) : null,
    ]);
    return preparedFrom(entry, all, voice, station, only);
}

/** There is something to choose before a character's voice goes: two models fit the computer, or none does. */
export const voiceToChoose = (prepared: Pick<Prepared, 'entry' | 'voice'>): boolean =>
    prepared.entry.kind === 'character' && (usableEngines(prepared.voice).filter(fitsDisk).length > 1 || noRoom(prepared.voice));

/**
 * The speaker's voice is the computer's, at the centre. The centre did not answer or did not switch: the step fails with
 * the reason; the computer gives no voice: «later», with what to switch on; switched, or so already: null, go on.
 */
async function toComputerVoice(api: InstallApi): Promise<Outcome | null> {
    let home;
    try {
        home = await api.homeVoice();
    } catch (e) {
        return { state: 'fail', note: tr.appPage.voiceSwitchFailed(problemOf(e)) };
    }
    if (!home.offered) return { state: 'later', note: tr.appPage.voiceNotOffered };
    if (home.chosen === 'computer') return null;
    try {
        await api.setHomeVoice('computer');
    } catch (e) {
        return { state: 'fail', note: tr.appPage.voiceSwitchFailed(problemOf(e)) };
    }
    return null;
}

/** Waits until the centre says it speaks with the computer's voice, and the computer is on the line. */
async function centreSpeaksComputer(api: InstallApi, show: Show): Promise<Outcome> {
    const until = Date.now() + STILL_MS;
    for (;;) {
        const home = await api.homeVoice().catch(() => null);
        if (home?.chosen === 'computer' && home.up) return { state: 'done' };
        if (home && home.offered && home.chosen !== 'computer') {
            const switched = await toComputerVoice(api);
            if (switched) return switched;
        }
        show(tr.appPage.voiceSwitching);
        if (Date.now() > until) return { state: 'later', note: tr.appPage.voiceNotSwitched };
        await sleep(3000);
    }
}

/** What the install of a package's own files is called: a character's, a theme's, a set's, an app's. */
function packageTitle(part: CatalogEntry, own: boolean, called: CalledBy | null): string {
    const t = tr.appPage;
    const word = called?.app.id === part.id ? called.word : wordOf(part);
    if (word) return t.stepWord(word);
    if (!own) return t.stepOther(tr.wizard.quote(part.title));
    if (part.kind === 'character') return t.stepCharacter;
    if (part.kind === 'theme') return t.stepTheme;
    if (part.kind === 'agent') return t.stepAgent;
    if (part.kind === 'set') return t.stepSet;
    return t.stepApp;
}

/**
 * The app was put in or switched on: wait until the hub says it runs, or why it does not. One that came in and did not
 * start is switched on once more: that is what «Попробовать ещё раз» is for, and the hub's answer says what is wrong.
 */
function startStep(api: InstallApi, id: string, title: string, part?: CharacterPart, before?: () => Promise<void>): StepPlan {
    return {
        key: `app:${id}`,
        title,
        seconds: 4,
        part,
        run: async () => {
            await before?.();
            let woken = false;
            const until = Date.now() + APP_WAIT_MS;
            for (;;) {
                const view = await api.packages().catch(() => null);
                const here = view?.packages.find((item) => item.id === id);
                if (here?.enabled && (here.state === 'loaded' || here.state === 'ready')) return { state: 'done' };
                if (here && (!here.enabled || here.problem)) {
                    if (woken) return { state: 'fail', note: here.problem ?? tr.appPage.startFailed };
                    woken = true;
                    await api.enablePackage(id);
                    continue;
                }
                if (Date.now() > until) return { state: 'fail', note: tr.appPage.startTimeout };
                await sleep(2000);
            }
        },
    };
}

/** The steps of an install. `choice` is a character's: with its voice or word off, their steps are not there. */
export function installPlan({
    prepared,
    station,
    choice = EVERYTHING,
    engine = defaultEngine(prepared.voice),
    onChanged,
}: {
    prepared: Prepared;
    station?: string;
    choice?: CharacterChoice;
    /** The voice model picked for a character; without a word, the one the panel would take. */
    engine?: string | null;
    onChanged?: () => void;
}): StepPlan[] {
    const t = tr.wizard;
    const api = installApi(station);
    const { entry, called } = prepared;
    // A word is the admin's to put in and to switch; for anyone else the choice of the character itself brings back the
    // word that rested.
    const parts = prepared.parts.filter((part) => part.id === entry.id || entry.kind !== 'character' || !wordOf(part) || (choice.word && canManage(part.kind)));
    const set = entry.kind === 'set';
    const sideOf = (part: CatalogEntry): CharacterPart | undefined => (entry.kind !== 'character' ? undefined : wordOf(part) ? 'word' : 'character');
    const steps: StepPlan[] = parts.map((part) => {
        // A set's app put in here is noted as the set's (`members`); a retry notes it if the note failed.
        let put = false;
        // Outside the home the hub does not give its rights with it: they are asked at first use, answered at home.
        let later = false;
        const own = part.id === entry.id;
        return {
            key: `pkg:${part.id}`,
            title: packageTitle(part, own, called),
            seconds: 2 + downloadMb(part) / MB_A_SECOND,
            part: sideOf(part),
            run: async () => {
                const stands = async (): Promise<boolean> => (await api.packagesCatalog()).packages.some((item) => item.id === part.id && isInstalled(item));
                if (!(await stands())) {
                    try {
                        const view = await api.installPackage(part.id, part.version, true, busRights(part).length > 0);
                        later = view?.rightsLater === true;
                    } catch (e) {
                        // It came in and did not start: the step that starts it says why, and tries again.
                        if (!runsCode(part) || !(await stands().catch(() => false))) throw e;
                    }
                    put = true;
                    onChanged?.();
                }
                if (set && !own && put) await api.noteSetMember(entry.id, 'app', part.id);
                return { state: 'done', rightsLater: later };
            },
        };
    });
    // A set's apps that do not come with it: each says why, none stops the rest.
    for (const app of prepared.skipped)
        steps.push({ key: `set:${app.id}`, title: t.quote(app.title), seconds: 0, run: async () => ({ state: 'skip', note: setAppNote(app) }) });
    const starts = parts.filter(runsCode).map((part) => {
        // One word listens in a home (docs/plans/wake-word-station.md): the one put in takes the place of the former.
        const word = wordOf(part);
        const title = word ? tr.appPage.stepWordOn : part.id === entry.id ? tr.appPage.stepStart : tr.appPage.stepStartOther(t.quote(part.title));
        const listens = called?.app.id === part.id ? called.id : part.id;
        return startStep(api, part.id, title, sideOf(part), word ? () => listenTo(station, listens) : undefined);
    });
    if (entry.kind === 'character') {
        const [answers, ...speaks] = characterSteps(api, prepared, choice, engine, steps, station);
        const [own, ...pairs] = steps;
        // What is quick goes first: it answers, its word listens. Its voice may take many minutes and comes last.
        return [own, answers, ...pairs, ...starts, ...speaks];
    }
    steps.push(...starts);
    // A theme is put in to be seen: the panel wears it at once, the former one is a press away.
    if (entry.kind === 'theme' && !station) steps.push({ key: 'theme', title: tr.appPage.stepWear, seconds: 1, run: () => wear(entry.id) });
    return steps;
}

/** The theme a package brings, by its id in the panel; null: none, or the hub did not say. */
export async function themeIdOf(id: string): Promise<string | null> {
    const { themes } = await home.packageThemes();
    const theme = themes.find((one) => one.package === id)?.theme as { id?: unknown } | undefined;
    return typeof theme?.id === 'string' ? theme.id : null;
}

async function wear(id: string): Promise<Outcome> {
    const theme = await themeIdOf(id);
    if (!theme) return { state: 'skip' };
    // The package first, then the choice: else the panel blinks with its default theme in between.
    await syncThemes();
    setTheme(theme);
    return { state: 'done' };
}

/** Whose voice is heard while a character's own is not, by its title; null: Alice's, or the hub does not say. */
export const otherVoiceOf = (voice: CharacterVoice | undefined): string | null => voice?.instead ?? (voice?.fallback?.installed ? voice.fallback.title : null);

/** What makes a character the home's: it answers, then its own voice comes to the computer and is switched on. */
function characterSteps(
    api: InstallApi,
    { entry, voice }: Prepared,
    choice: CharacterChoice,
    engine: string | null,
    before: StepPlan[],
    station?: string,
): StepPlan[] {
    const t = tr.wizard;
    const steps: StepPlan[] = [];
    // The home's voice is the business of those who manage its models. For anyone else the character answers, and a
    // computer that gives the voice puts its own in by itself.
    const mine = can('models.manage');
    /** Its own voice comes by these steps; not when no model of it goes on the computer, or there is no room for one. */
    const own = mine && choice.voice === true && (!voice?.plan || voiceFits(voice));
    // The model goes to the centre before every step, and its answer is waited for (21.11): the character stood up and
    // the centre told its computer sooner than the choice was kept, and another model was put in. The centre keeps it by
    // the package. Not kept: the first step fails with the centre's words, a retry keeps it again.
    const left = voice?.chosen === WITHOUT_VOICE;
    const keep = own ? (voice?.plan ? engine : left ? '' : null) : mine && choice.voice === false && voice?.turbo && !left ? WITHOUT_VOICE : null;
    if (keep !== null && before[0]) {
        const first = before[0].run;
        before[0] = {
            ...before[0],
            run: async (show) => {
                const kept = api.setHomeVoiceEngine({ package: entry.id }, keep);
                // An older centre cannot leave the voice out: its computer brings it, and the character's row says so.
                await (keep === WITHOUT_VOICE ? kept.catch(() => null) : kept);
                return first(show);
            },
        };
    }
    const tones = choice.tones ? { tones: choice.tones } : {};
    /** The character as it stands in the home. */
    const standing = async (): Promise<CharacterView> => {
        const character = (await api.characters()).characters.find((item) => item.package?.id === entry.id);
        if (!character) throw new Error(tr.appPage.startTimeout);
        return character;
    };
    // Memory is tight (428): the hub said so and why; «Попробовать ещё раз» goes anyway.
    let tight = false;
    let asked = false;
    /** Its own voice from the hub itself, asked for once. Where it cannot be, no like one is downloaded unasked. */
    const askVoice = async (): Promise<void> => {
        if (asked) return;
        try {
            const character = await standing();
            await api.chooseCharacter(character.id, { ...tones, word: false, install: character.voice.state !== 'fallback', ...(tight ? { anyway: true } : {}) });
            asked = true;
        } catch (e) {
            tight = isTight(e);
            throw e;
        }
    };
    /**
     * Its voice from the hub itself: the character's state says how it goes, and the voice that waits there says what
     * holds it. What is still to come has the waiting voice's own pill, so it is not told of twice.
     */
    const ownVoiceComes = async (show: Show): Promise<Outcome> => {
        let last: number | undefined;
        let moved = Date.now();
        let gone = 0;
        for (;;) {
            const now = (await standing().catch(() => null))?.voice;
            if (now?.state === 'ready' && now.speaks !== false) return { state: 'done' };
            const pending = station ? null : ((await home.homeVoiceWaiting().catch(() => null))?.pending ?? null);
            const waits = pending?.modelId.startsWith(`own:c-${entry.id}-`) ? pending : null;
            if (waits && asksOwner(waits)) {
                // «Попробовать ещё раз» asks for it anew, over the hub's warning when little memory held it.
                asked = false;
                tight = waits.state === 'tight';
                return { state: 'fail', note: waits.reason ?? undefined };
            }
            // It neither speaks nor comes: it cannot be here, or a person sent it away. Seen twice, for the moment
            // between the two.
            gone = now && !waits && now.state !== 'installing' ? gone + 1 : 0;
            if (gone > 1) {
                const other = otherVoiceOf(now);
                return { state: 'skip', note: other ? tr.appPage.otherVoice(other) : undefined };
            }
            const percent = now?.progress ?? waits?.progress;
            if (percent !== last) {
                last = percent;
                moved = Date.now();
            }
            show(undefined, last);
            if (Date.now() - moved > STILL_MS) return { state: 'later', note: tr.appPage.voiceLater, told: true };
            await sleep(2000);
        }
    };
    steps.push({
        key: 'character',
        title: tr.appPage.stepAnswers,
        seconds: 1,
        part: 'character',
        run: async () => {
            const character = await standing();
            // Its voice is asked for apart and last: what holds it back (little memory, a long download) holds back
            // neither the manner nor the word.
            await api.chooseCharacter(character.id, { ...tones, voice: false, ...(choice.word ? {} : { word: false }) });
            // Without its own voice it speaks with the like one, where that is here; its own that is here is left alone.
            if (!own && mine && character.voice.state !== 'ready')
                await api.chooseCharacter(character.id, { ...tones, word: false, install: false }).catch(() => null);
            return { state: 'done' };
        },
    });
    if (!own) return steps;
    const part = 'voice' as const;
    // The computer gave the voice's plan: its model with its own percent, then the character's voice for it.
    const turbo = voice?.turbo;
    const chosen = voice?.plan?.engines.find((one) => one.id === engine);
    if (turbo && voice.plan && chosen) {
        const read = () => api.homeVoicePlan({ package: entry.id }).catch(() => null);
        /** The model did not come: «Попробовать ещё раз» names it to the computer anew, which starts it again. */
        let again = false;
        /** Waits while it moves; standing still for STILL_MS, it catches up by itself. */
        const follow = async (show: Show, done: (fresh: HomeVoicePlan) => boolean, how: (fresh: HomeVoicePlan) => { note?: string; percent?: number }): Promise<Outcome> => {
            // A failure from before is not this try's: it is believed when nothing else comes for half a minute.
            let doubt = again || voice.plan?.failed ? 10 : 0;
            if (again) await api.setHomeVoiceEngine({ package: entry.id }, chosen.id);
            again = false;
            let last = '';
            let moved = Date.now();
            for (;;) {
                const fresh = await read();
                if (fresh && !fresh.turbo?.up) return { state: 'later', note: tr.appPage.voiceAway };
                if (fresh && done(fresh)) return { state: 'done' };
                if (fresh?.plan?.progress) doubt = 0;
                else if (fresh?.plan?.failed && doubt-- <= 0) {
                    again = true;
                    return { state: 'fail', note: fresh.plan.failed };
                }
                const now = fresh ? how(fresh) : {};
                const said = `${now.note ?? ''}|${now.percent ?? ''}`;
                if (said !== last) {
                    last = said;
                    moved = Date.now();
                }
                show(now.note, now.percent);
                if (Date.now() - moved > STILL_MS) return { state: 'later', note: tr.appPage.voiceLater };
                await sleep(3000);
            }
        };
        if (chosen.state !== 'ready')
            steps.push({
                key: 'model',
                title: tr.appPage.stepVoiceLoad,
                seconds: Math.max(20, (chosen.totalMb ?? chosen.diskMb) / MB_A_SECOND),
                part,
                run: async (show) => {
                    // The model that is really put in for this character's voice: the computer names it in `plan.chosen`
                    // (21.11: another one came, while the step waited for the picked one); an older computer: the picked one.
                    const coming = (fresh: HomeVoicePlan) =>
                        fresh.plan?.engines.find((one) => one.id === (fresh.plan?.chosen ?? chosen.id)) ?? fresh.plan?.engines.find((one) => one.id === chosen.id);
                    const outcome = await follow(
                        show,
                        (fresh) => coming(fresh)?.state === 'ready',
                        (fresh) => {
                            const going = fresh.plan?.progress;
                            const row = coming(fresh);
                            if (going?.stage !== 'model' || !row || going.engine !== row.id) return {};
                            const percent = going.percent ?? undefined;
                            // It stood still and starts again: the computer says so in its own words.
                            if (going.detail && /стоял|stood|stalled/i.test(going.detail)) return { note: going.detail, percent };
                            return { note: going.totalMb ? tr.appPage.loaded(planGb(going.doneMb), planGb(going.totalMb)) : (going.detail ?? undefined), percent };
                        },
                    );
                    return outcome.state === 'done' ? { state: 'done', note: t.engineReady } : outcome;
                },
            });
        steps.push({
            key: 'voice',
            title: tr.appPage.stepVoiceOn,
            seconds: 15,
            part,
            run: async (show) => {
                // The home speaks with the computer's voice, and that voice is the character's. The centre switches it, and
                // a refusal is said in words: a silent one left the speaker on Alice while the voice stood ready.
                const switched = await toComputerVoice(api);
                if (switched) return switched;
                const outcome = await follow(
                    show,
                    (fresh) => !!fresh.plan?.voiceOn,
                    (fresh) => {
                        const going = fresh.plan?.progress;
                        return going?.stage === 'voice' ? { percent: going.percent ?? undefined } : {};
                    },
                );
                if (outcome.state !== 'done') return outcome;
                // Done is when the centre speaks with it, not when it is ready on the computer.
                return centreSpeaksComputer(api, show);
            },
        });
    } else
        steps.push({
            key: 'voice',
            title: tr.appPage.stepVoiceOn,
            seconds: 15,
            part,
            run: async (show) => {
                await askVoice();
                const until = Date.now() + VOICE_WAIT_MS;
                let switched = false;
                for (;;) {
                    // A hub that leans on no computer has no «whose voice»: the choice of the character puts it in there.
                    const home = await api.homeVoice().catch(() => null);
                    if (!home?.offered) return ownVoiceComes(show);
                    if (home.chosen !== 'computer' && !switched) {
                        switched = true;
                        try {
                            await api.setHomeVoice('computer');
                        } catch (e) {
                            return { state: 'fail', note: tr.appPage.voiceSwitchFailed(problemOf(e)) };
                        }
                        continue;
                    }
                    if (home.up) return { state: 'done' };
                    if (home.reached === false) return { state: 'later', note: tr.appPage.voiceAway };
                    if (Date.now() > until) return { state: 'later', note: tr.appPage.voiceLater };
                    await sleep(3000);
                }
            },
        });
    return steps;
}

/** The steps of an update: the new version comes, and an app that is on starts again. */
export function updatePlan({
    entry,
    station,
    on,
    rights,
    onChanged,
}: {
    entry: CatalogEntry;
    station?: string;
    /** It works now: the update ends when the new version runs. */
    on: boolean;
    /** The page named what the new version asks for besides: approved with the press. */
    rights?: boolean;
    onChanged?: () => void;
}): StepPlan[] {
    const api = installApi(station);
    const steps: StepPlan[] = [
        {
            key: `update:${entry.id}`,
            title: entry.version ? tr.appPage.stepUpdate(entry.version) : tr.appPage.stepApp,
            seconds: 2 + downloadMb(entry) / MB_A_SECOND,
            run: async () => {
                const view = await api.updatePackage(entry.id, rights);
                onChanged?.();
                return { state: 'done', rightsLater: view?.rightsLater === true };
            },
        },
    ];
    if (on && runsCode(entry)) steps.push(startStep(api, entry.id, tr.appPage.stepStart));
    return steps;
}

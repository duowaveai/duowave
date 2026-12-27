// The page of a character (docs/plans/app-windows.md, stage 7; the owner's word of 23.12): a character is three things
// that work together, its manner, its voice and the word it is called by. The page shows them as one list, one button
// puts all three in or brings them all back («Выбрать»), and each says how it stands.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { type ActiveCharacter, type CharacterView, type HomeVoice, type HomeVoicePlan, type PersonaInfo, WITHOUT_VOICE, api, can, isTight, problemOf } from '../api';
import { rightNames } from '../bus/rights';
import { formatList, language, tr } from '../i18n';
import { KCharacter, KMic, KSliders, KSpeaker, KText, KTrash, KWarn } from '../kit/icons';
import { Button, Note, RowGroup, StatusDot, Toggle } from '../kit/parts';
import { Mark } from '../kit/frame';
import { type CalledBy, calledBy, wordOf } from '../magicplace/called';
import { whyNot } from '../magicplace/newer';
import { type CharacterChoice, type CharacterPart, atSpeaker, plainName, preparedFrom, setAppNote, voiceOfHome, voiceToChoose } from '../magicplace/plan';
import type { Run } from '../magicplace/runs';
import { failNote, startInstall } from '../magicplace/runs';
import { namedLanguages } from '../magicplace/speaks';
import { MannerChips, Regulators } from '../screens/characters';
import { hasManners, mannerOf, mannerTitle, positionsOf } from '../screens/manners';
import { PersonaEditor } from '../screens/persona';
import { listenTo, restWord } from '../screens/call-words';
import { canManage, isBlocked, isInstalled, useEngines, usePackageActions } from '../screens/catalog';
import { languageName } from '../screens/local-asr';
import { usePanel } from '../shell/context';
import { diffText } from '../ui/diff';
import { EnginePicker, defaultEngine, noRoom, planGb, usableEngines, voiceFits } from '../ui/voice-plan';
import { useAppVoice } from '../voice/app-voice';
import { onComputer } from '../voice-input';
import { AboutFold, AccessFold, VersionsFold } from './folds';
import type { PageModel } from './model';
import { ActRow, Beside, Call, Fold, Folds, Line, Part, Samples, Tick } from './parts';
import { Asks, Blocked, Frame, News, RemovalNote, Warnings, besideRun, callingWord, listeningWord, type Main } from './shared';
import { inOneLine, splitText } from './text';

/** The character of a page as the home has it: itself, who answers now, its text. */
function useCharacter(page: PageModel) {
    const panel = usePanel();
    const [list, setList] = useState<CharacterView[] | null>(null);
    const [active, setActive] = useState<ActiveCharacter | null>(null);
    const [persona, setPersona] = useState<PersonaInfo | null>(null);
    const read = async (): Promise<void> => {
        const [view, text] = await Promise.all([page.api.characters().catch(() => null), page.station ? null : api.persona().catch(() => null)]);
        setList(view?.characters ?? []);
        setActive(view?.active ?? null);
        if (text) setPersona(text);
    };
    useEffect(() => {
        void read();
    }, [page.id, page.station, panel.version, page.run?.state, page.run?.installed]);
    const character = list?.find((one) => one.id === page.id) ?? list?.find((one) => one.package?.id === page.id) ?? null;
    // While its voice installs the row follows it.
    const installing = character?.voice.state === 'installing';
    useEffect(() => {
        if (!installing) return;
        const timer = window.setInterval(() => void read(), 2000);
        return () => window.clearInterval(timer);
    }, [installing]);
    const answers = active?.id ? list?.find((one) => one.id === active.id) : undefined;
    return { character, active, answers, persona, setPersona, read, known: list !== null };
}

/** How its voice would go on the home's computer, and whose voice answers now. `undefined`: still being read. */
function useVoice(page: PageModel, character: CharacterView | null) {
    const panel = usePanel();
    const [plan, setPlan] = useState<HomeVoicePlan | null | undefined>(undefined);
    const [home, setHome] = useState<HomeVoice | null>(null);
    const of = page.entry ? { package: page.entry.id } : character ? { character: character.id } : null;
    const read = async (): Promise<void> => {
        if (!of || !can('station.view')) return setPlan(null);
        const fresh = await voiceOfHome(page.api, of);
        setPlan(fresh.plan);
        setHome(fresh.home);
    };
    // What to ask about is known at once from the catalog's card: the voice does not wait for the page's own reading.
    useEffect(() => {
        if (of || page.read) void read();
    }, [page.read && !of, of?.package, of?.character, page.station, panel.version, page.run?.state]);
    // While the computer puts a voice in, the row follows it.
    const going = !!plan?.plan?.progress;
    useEffect(() => {
        if (!going) return;
        const timer = window.setInterval(() => void read(), 3000);
        return () => window.clearInterval(timer);
    }, [going]);
    return { plan, home, read, setHome };
}

/** How a part of the character goes while its run goes on; null: the run does not touch it. */
function partOnItsWay(run: Run | null, part: CharacterPart): { sub: string; end?: ComponentChildren } | null {
    const t = tr.appPage;
    const steps = run?.steps.filter((step) => step.part === part) ?? [];
    if (!run || steps.length === 0) return null;
    const failed = steps.find((step) => step.state === 'fail');
    if (failed) {
        // Once the run has ended, why stands beside the button; the row says it until then, and what the button does not.
        const what = part === 'voice' ? t.voiceFailed : part === 'word' ? t.wordFailed : t.notStarted;
        const said = run.state === 'failed' && failed.note === failNote(run);
        return { sub: said ? what : (failed.note ?? what), end: <StatusDot tone="danger" /> };
    }
    const going = steps.find((step) => step.state === 'run');
    if (going) return { sub: going.note ? t.stepWithNote(going.title, going.note) : going.title, end: <i class="k-spinner" aria-hidden="true" /> };
    if (steps.some((step) => step.state === 'wait')) return { sub: t.partWaits };
    const said = steps.find((step) => (step.state === 'skip' || step.state === 'later') && step.note);
    if (said) return { sub: said.note as string };
    return run.state === 'done' ? null : { sub: t.partReady, end: <Tick small /> };
}

export function CharacterPage({ page: given, onClose, onRemoved }: { page: PageModel; onClose: () => void; onRemoved?: () => void }) {
    const t = tr.appPage;
    const c = tr.characters;
    const panel = usePanel();
    const who = useCharacter(given);
    const { character, active, answers } = who;
    // A character of the hub itself has no package: it is always here.
    const page: PageModel =
        character && !given.here ? { ...given, here: true, first: false, title: character.title, stage: given.run?.state ?? 'have' } : given;
    const { entry, run, stage } = page;
    const local = !page.station;
    const mayEdit = can('persona.edit');
    const speaking = !!character && active?.id === character.id;
    const actions = usePackageActions(page.changed, page.station);
    const voice = useVoice(page, character);
    const { plan, home } = voice;
    const lab = useEngines();
    const ear = useAppVoice();
    /** What the person left on or off themselves; null: as it stands. */
    const [picks, setPicks] = useState<{ voice: boolean | null; word: boolean | null }>({ voice: null, word: null });
    const [picked, setPicked] = useState<string | null>(null);
    /** The hub warned that memory is tight for its voice: the next press goes anyway. */
    const tight = useRef(false);
    const [moved, setMoved] = useState<Record<string, number> | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
    const [draft, setDraft] = useState<string | null>(null);
    useEffect(() => setMoved(null), [character?.id, active?.id]);

    const act = async (what: string, job: () => Promise<string | null>): Promise<void> => {
        setBusy(what);
        setSaid(null);
        try {
            const text = await job();
            if (text) setSaid({ ok: true, text });
            // The voice, the word or the whole of it was set by hand: how the last run ended is no news any more.
            if (what === 'voice' || what === 'word' || what === 'choose') page.settled();
        } catch (e) {
            setSaid({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(null);
            page.changed();
            void who.read();
            void voice.read();
        }
    };

    // ── The word ──
    const speaker = atSpeaker(page.station);
    /** Its own word, from its package or an app apart, else the home's; the app of that word hears it. */
    const called = calledBy(entry, page.all, speaker);
    const word = called?.word ?? null;
    const wordApp = called?.app;
    const wordHere = !!wordApp && isInstalled(wordApp);
    const appRuns = wordHere && wordApp.on !== false;
    // On a computer a word is heard only while its ear waits for it.
    const deaf = !speaker && ear?.word === false;
    const appView = page.packages.find((item) => item.id === wordApp?.id);
    const told = page.packages.find((item) => item.id === called?.id)?.word;
    /** One who may not read the packages takes the character's own word for heard while the character answers. */
    const wordOn = appRuns && !deaf && (told ? told.listens : called?.whose !== 'own' || speaking);
    /** Switched off by a person, so it stays off; one that only gave way to another character's word comes back. */
    const wordLeftOff = wordHere && !wordOn && (!!told?.leftOff || (appRuns ? deaf : !!appView && !appView.offFor));
    const wordCan = !!wordApp && canManage(wordApp.kind) && (wordHere || !isBlocked(wordApp));
    const listens = deaf ? null : listeningWord(page);
    const otherWord = listens && listens.id !== called?.id ? listens.word : null;
    /** How it is called without this word: a character's own one gives its place back to the home's on a computer. */
    const before = deaf ? null : called?.whose === 'own' && !speaker && wordOn ? wordOf(called.app) : callingWord(page, called?.id);
    /** Switches the word on, whatever stands here: the app that hears it comes first. */
    const bringWord = async (by: CalledBy): Promise<void> => {
        if (!isInstalled(by.app)) await page.api.installPackage(by.app.id, by.app.version, false, true);
        await listenTo(page.station, by.id);
    };
    const setWord = (on: boolean) =>
        called &&
        void act('word', async () => {
            await (on ? bringWord(called) : restWord(page.station, called.id));
            return null;
        });

    // ── The voice ──
    const engine = picked ?? defaultEngine(plan);
    const chosen = usableEngines(plan).find((one) => one.id === engine);
    const mayVoice = can('models.manage');
    /** The centre names the character to the computer that gives the voice, and that one puts its voice in by itself. */
    const byComputer = !!plan?.turbo;
    /** That computer is asleep or off: the voice comes when it is back. */
    const away = !!plan?.turbo && !plan.turbo.up;
    // The models its voice can go with: one that cannot run at this hub is not offered, one that is here comes first.
    const models = (entry?.needs ?? []).filter((one) => one.kind === 'engine');
    const fit = page.station ? models : models.filter((one) => lab?.[one.id] !== 'unsupported');
    const need = character?.voice.needs ?? (page.station ? undefined : fit.find((one) => lab?.[one.id] === 'ready')) ?? fit[0];
    const state = character?.voice.state;
    /** The like voice that is here already: a speaker has none, it knows only the id. */
    const spare = character?.voice.fallback?.installed ? character.voice.fallback : null;
    /** The home has no computer that gives a voice (one asleep is one), and the hub has no voice server of its own. */
    const voiceless = !plan?.turbo && home?.own === false;
    /** It has a voice of its own that this home can give it. */
    const canVoice = plan?.plan ? voiceFits(plan) : byComputer ? models.length > 0 : !voiceless && (state ? state === 'ready' || state === 'needs' || state === 'installing' : !!need);
    const here = state === 'ready' || (!page.station && !!need && lab?.[need.id] === 'ready');
    const loads = plan?.plan ? (chosen && chosen.state !== 'ready' ? (chosen.totalMb ?? chosen.diskMb) : 0) : here ? 0 : (need?.downloadMb ?? need?.diskMb ?? 0);
    const computer = plan?.plan?.computer ?? plan?.turbo?.name ?? null;
    /** The person looks at the page from the computer that would give the voice. */
    const onIt = !page.station && !!panel.health?.placement && onComputer();
    /** The home speaks with its very voice now. */
    const own = plan?.plan ? plan.plan.voiceOn && (!home || home.chosen === 'computer') : (character?.voice.speaks ?? state === 'ready') && (!home?.offered || home.chosen === 'computer');
    /** How far its voice is on its way: the hub's own model, or the one the computer puts in for it. */
    const going = plan?.plan?.progress;
    const coming = state === 'installing' ? (character?.voice.progress ?? 0) : going && going.engine === (plan?.plan?.chosen ?? engine) ? (going.percent ?? 0) : null;
    /** Whose voice is heard now, when it is not its own. */
    const heardNow = ((): string => {
        if (!speaker) return character?.voice.instead ? t.otherVoice(character.voice.instead) : c.voiceNoneSub;
        if (!home || home.chosen === 'alice') return t.aliceVoice;
        if (home.chosen === 'computer' && plan?.turbo && !plan.turbo.up) return tr.models.computerDown;
        return home.chosen === 'computer' && home.voice ? t.otherVoice(home.voice) : c.voiceNoneSub;
    })();
    /** Whose voice will be heard without its own: left out by its switch, or not to be had here. */
    const other = ((): string => {
        if (!canVoice && mayVoice) {
            // A like one takes its place: the computer's, while the speaker speaks with the computer's voice, or the one here.
            const like = speaker ? home?.chosen === 'computer' && plan?.plan?.fallback : spare;
            if (like) return t.willOtherVoice(like.title);
            // Which voice takes its place, a hub that has voices says only once the character is here. A plan says why itself.
            // A character with no voice of its own says so whatever the plan is.
            if (!speaker && !character && !voiceless && (!plan?.plan || models.length === 0)) return models.length > 0 ? c.voiceUnsupported : c.voiceNone;
        }
        return speaker && (!home || home.chosen === 'alice') ? t.willAliceVoice : t.voiceSame;
    })();

    // ── The parts ──
    // A character without a word of its own leaves the home's as it is: heard now, it is called by it too.
    const wordStays = called?.whose === 'home' ? appRuns && !deaf : !wordLeftOff;
    const choice = { voice: picks.voice ?? plan?.chosen !== WITHOUT_VOICE, word: picks.word ?? wordStays };
    /** Its voice comes with the press: as the switch stands, or by the computer's own doing for one who may not say. */
    const brings = canVoice && (mayVoice ? choice.voice : byComputer);
    const live = page.here && speaking;
    const prepared = entry ? preparedFrom(entry, page.all, plan ?? null, page.station) : null;
    const canChoose = page.here && !speaking && !!character && mayEdit;
    const choosing = (stage === 'before' && page.manage) || (canChoose && stage !== 'run');
    const manner = character ? positionsOf(character.tones, moved ?? (speaking ? active?.tones : null)) : {};
    const mannerName = character && hasManners(character.tones) ? mannerOf(manner) : null;
    const spoken = namedLanguages(entry?.speaks ?? entry?.languages ?? [], language());
    const languages = [...spoken.named.map(languageName), ...(spoken.more > 0 ? [tr.egress.andMore(spoken.more)] : [])];

    const voiceRow = ((): { sub: string; end?: ComponentChildren } => {
        const onItsWay = partOnItsWay(run, 'voice');
        if (onItsWay) return onItsWay;
        if (plan === undefined) return { sub: tr.apps.reading };
        const two = (...said: Array<string | null | undefined>) => ({ sub: inOneLine(said, language()) });
        if (live && own) {
            const back = !!home?.offered || (!page.station && !!spare);
            return { sub: t.ownVoiceNow, end: mayEdit && mayVoice && back ? voiceToggle(true) : undefined };
        }
        if (voiceless && models.length > 0) return two(live ? heardNow : other, t.voiceNeedsComputer);
        if (noRoom(plan)) return two(live ? heardNow : other, t.voiceNoPlace);
        if (live) {
            if (coming !== null) return { sub: t.ownVoiceComes, end: <span class="k-ap-small">{t.percent(Math.round(coming))}</span> };
            if (away) return two(heardNow, canVoice && home?.chosen === 'alice' && plan?.chosen !== WITHOUT_VOICE ? t.voiceAway : null);
            // It cannot be here: why, when the hub knows. Else what the switch would bring, and what came of the last try.
            if (!canVoice) return two(heardNow, character?.voice.reason);
            const line = plan?.plan?.failed ?? (loads ? t.ownVoiceWould(planGb(loads)) : null);
            return { ...two(heardNow, line), end: mayEdit && mayVoice ? voiceToggle(false) : undefined };
        }
        if (!canVoice) return two(other, state === 'fallback' || state === 'unsupported' ? character?.voice.reason : null);
        const load = away ? t.voiceAway : loads ? (computer && !onIt ? t.ownVoiceLoadOn(planGb(loads), computer) : t.ownVoiceLoad(planGb(loads))) : t.ownVoiceReady;
        return {
            sub: brings ? load : other,
            end: choosing && mayVoice ? <Toggle checked={choice.voice} label={t.partVoice} onChange={(on) => setPicks({ ...picks, voice: on })} /> : undefined,
        };
    })();
    /** The voice of the character who answers: on, it comes by the same steps; off, the home speaks as it can without it. */
    function voiceToggle(on: boolean): ComponentChildren {
        const off = async (): Promise<null> => {
            if (home?.offered) voice.setHome(await page.api.setHomeVoice('alice'));
            else if (spare) await api.activateTts(spare.cardId);
            return null;
        };
        return <Toggle checked={on} busy={busy === 'voice'} label={t.partVoice} onChange={(next) => (next ? choose({ voice: true, word: wordOn }) : void act('voice', off))} />;
    }

    const wordRow = ((): { sub: ComponentChildren; end?: ComponentChildren } | null => {
        if (!wordApp || !word) return null;
        const going = partOnItsWay(run, 'word');
        if (going) return going;
        const offWords = before ? t.wordOff(before) : t.wordOffMic;
        if (!wordHere && isBlocked(wordApp)) return { sub: whyNot(wordApp) ?? offWords };
        if (!wordCan && !wordHere) return { sub: t.wordAdmin };
        if (wordApp.asleep) return { sub: t.asleep };
        if (live || (page.here && !choosing)) {
            const now = wordOn ? (speaker ? t.wordStationNow(word) : t.wordComputerNow(word)) : before ? t.wordOffNow(before) : t.wordOffMic;
            return { sub: now, end: wordCan ? <Toggle checked={wordOn} busy={busy === 'word'} label={t.partWord(word)} onChange={setWord} /> : undefined };
        }
        // Two thoughts, a line each: how a sentence ends is each language's own.
        const waits = (
            <>
                {speaker ? t.wordStation : t.wordComputer}
                {otherWord && <br />}
                {otherWord && t.wordReplaces(otherWord)}
            </>
        );
        // Only the admin switches a word on; for anyone else the hub brings back the one that rested.
        const mine = wordCan || !wordLeftOff;
        return {
            sub: choice.word ? waits : offWords,
            end: choosing && mine ? <Toggle checked={choice.word} label={t.partWord(word)} onChange={(on) => setPicks({ ...picks, word: on })} /> : undefined,
        };
    })();

    const characterSub =
        partOnItsWay(run, 'character') ??
        { sub: page.here && mannerName ? t.mannerNow(mannerTitle(mannerName)) : languages.length > 0 ? t.speaks(formatList(languages)) : c.textAbout };

    // ── The press ──
    /** Puts all three in, or brings back the ones that stand here: the same steps, the same button. */
    function choose(how: CharacterChoice): void {
        if (!character && !entry) return;
        if (!prepared || (character && page.id !== entry?.id)) {
            // A character of the hub itself, one the catalog no longer has, or one of several in a package: nothing to
            // install, only to choose. Where its own voice cannot be, the like one that is here takes its place.
            const speech = !mayVoice || (canVoice && !how.voice) ? { voice: false } : { install: canVoice, ...(tight.current ? { anyway: true } : {}) };
            void act('choose', async () => {
                try {
                    await page.api.chooseCharacter(character!.id, { tones: manner, ...speech, ...(how.word ? {} : { word: false }) });
                    tight.current = false;
                } catch (e) {
                    tight.current = isTight(e);
                    throw e;
                }
                if (called && how.word && !wordOn && wordCan) await bringWord(called);
                return null;
            });
            return;
        }
        const what = page.here ? 'choose' : 'install';
        const parts = { voice: canVoice ? how.voice : null, word: how.word && (wordCan || wordHere) };
        startInstall({ prepared, what, station: page.station, choice: { ...parts, ...(moved ? { tones: manner } : {}) }, engine, onChanged: page.changed });
    }
    const ready = plan !== undefined && page.read;
    const update: Main | null = entry?.state === 'update' && page.manage ? { label: tr.magicplace.update, kind: 'accent', act: page.update } : null;
    const main = ((): Main | null => {
        if (stage === 'failed') return page.manage ? { label: t.retry, act: page.retry } : null;
        if (stage === 'before') return page.manage ? { label: tr.magicplace.install, disabled: !ready || !entry, act: () => choose(choice) } : null;
        if (canChoose && stage !== 'done') return { label: t.choose, busy: busy === 'choose', disabled: !ready || !!character?.problem, act: () => choose(choice) };
        return stage === 'update' ? update : null;
    })();
    const extra =
        update && main && main !== update ? (
            <Button kind="outline" onClick={update.act}>
                {update.label}
            </Button>
        ) : null;

    const name = plainName(page.title);
    const heard = wordOn ? word : before;
    const done =
        run?.what === 'update'
            ? t.readyVersion(entry?.version ?? '')
            : run?.steps.some((step) => step.part === 'voice' && step.state === 'later')
              ? t.readyVoiceLater
              : heard
                ? heard === tr.wizard.alice && !wordOn
                    ? t.readyAlice(name)
                    : tr.wizard.sayWord(heard)
                : t.readyMic;
    const permissions = [...new Set([...(page.view?.permissions ?? entry?.permissions ?? []), ...(wordApp && (wordHere || choice.word) ? (wordApp.permissions ?? []) : [])])];
    const otherCall = !!called && choice.word && !wordOn;
    const parts = [t.partCharacter, brings, otherCall].filter(Boolean).length;
    const beside = ((): ComponentChildren => {
        const going = besideRun(page, done);
        if (going) return going;
        if (stage === 'blocked') return null;
        if (stage === 'before') {
            if (!page.manage) return <Beside>{tr.catalog.onlyCharacterEditor}</Beside>;
            if (!brings && !rightNames(permissions)) return <Beside>{other}</Beside>;
            return <Asks page={page} permissions={permissions} also={brings && loads > 0 ? t.loadsVoice(planGb(loads)) : null} />;
        }
        if (character?.problem)
            return (
                <Beside tone="danger" title={c.pillDoesntFit}>
                    {character.problem}
                </Beside>
            );
        if (speaking) return stage === 'update' ? <Beside>{t.updateFrom(page.view?.version ?? character?.package?.version ?? '', entry?.version ?? '')}</Beside> : <Beside tone="ok">{t.answersNow}</Beside>;
        if (!mayEdit) return <Beside>{c.adminChangesCharacter}</Beside>;
        return <Beside>{parts === 3 ? t.chooseChanges : parts === 2 ? (otherCall ? t.chooseChangesWord : t.chooseChangesTwo) : t.chooseChangesOne}</Beside>;
    })();

    const { line, text } = splitText(character?.description || entry?.description);
    const samples = page.here && character ? character.samples.map((sample) => sample.url) : (entry?.preview?.samples ?? []).map((url) => page.api.mediaPath(url));
    const greeting = page.here ? character?.samples[0]?.text : undefined;
    const fresh = speaking && active?.update ? updateText(active, who.persona, character!.id) : null;
    const diff = fresh && who.persona ? diffText(who.persona.persona, fresh) : null;
    const standing = speaking ? (who.persona?.persona ?? '') : (who.persona?.presets.find((preset) => preset.id === character?.id)?.text ?? '');
    const setTones = (next: Record<string, number>): void => {
        setMoved(next);
        if (speaking && character)
            void act('tones', async () => {
                await page.api.chooseCharacter(character.id, { tones: next, voice: false, word: false });
                return c.mannerApplied;
            });
    };
    const chips = !!character && hasManners(character.tones);
    const showManner = page.here && !!character && character.tones.length > 0 && run?.what !== 'install' && stage !== 'run';
    const packageId = page.view?.id ?? character?.package?.id ?? '';
    const removable = page.manage && !!packageId && stage !== 'run';
    const skipped = prepared?.skipped ?? [];

    return (
        <Frame
            page={page}
            kind="character"
            image={entry?.preview?.image ? undefined : character?.avatar}
            face={
                character?.builtin
                    ? (size) => (
                          <span class="k-ap-ico is-round" style={size ? { '--s': `${size}px` } : undefined} aria-hidden="true">
                              <Mark size={size ?? 104} />
                          </span>
                      )
                    : undefined
            }
            line={line}
            main={main}
            extra={extra}
            beside={beside}
            onClose={onClose}
        >
            {stage === 'blocked' && <Blocked page={page} />}
            {said && <Note tone={said.ok ? undefined : 'danger'}>{said.text}</Note>}
            <News page={page} />
            <Warnings page={page} permissions={page.more}>
                {character?.voiceOrigin === 'unknown' && <Line warn icon={KWarn} title={c.voiceNotChecked} sub={c.unknownVoiceOwner} />}
            </Warnings>
            {fresh && (
                <section class="k-ap-news">
                    <h3>{c.newVersionOtherCharacter}</h3>
                    {diff ? (
                        <div class="k-set-char-diff" aria-label={c.whatChanges}>
                            {diff.map((part, at) => (
                                <span key={at} class={`is-${part.op}`}>
                                    {part.op === 'del' ? '− ' : part.op === 'add' ? '+ ' : ''}
                                    {part.text}
                                </span>
                            ))}
                        </div>
                    ) : (
                        <p>{c.readingChanges}</p>
                    )}
                    <p>
                        {active?.edited ? c.editedKept : ''}
                        {c.untilUpdate}
                    </p>
                    {mayEdit && (
                        <Button
                            kind="outline"
                            busy={busy === 'text'}
                            onClick={() =>
                                void act('text', async () => {
                                    await page.api.chooseCharacter(character!.id, { tones: manner, voice: false, word: false });
                                    return c.updated;
                                })
                            }
                        >
                            {c.update}
                        </Button>
                    )}
                </section>
            )}
            <Part title={t.whatIn}>
                <RowGroup>
                    <Line icon={KCharacter} title={t.partCharacter} sub={characterSub.sub} end={'end' in characterSub ? characterSub.end : undefined} />
                    <Line icon={KSpeaker} title={t.partVoice} sub={voiceRow.sub} end={voiceRow.end} />
                    {wordRow && word && <Line icon={KMic} title={t.partWord(word)} sub={wordRow.sub} end={wordRow.end} />}
                    {(prepared?.parts ?? [])
                        .filter((item) => item.id !== entry?.id && item.id !== wordApp?.id)
                        .map((item) => (
                            <Line key={item.id} icon={KCharacter} title={item.title} sub={entry?.companions?.find((pair) => pair.id === item.id)?.why ?? undefined} />
                        ))}
                    {skipped.map((item) => (
                        <Line key={item.id} icon={KCharacter} title={item.title} sub={setAppNote(item)} />
                    ))}
                </RowGroup>
            </Part>
            {choosing && mayVoice && choice.voice && prepared && (voiceToChoose(prepared) || chosen?.ramFits === false) && <EnginePicker plan={plan} engine={engine} onSelect={setPicked} awaySaid />}
            {showManner && character && (
                <Part title={t.manner}>
                    {chips && <MannerChips positions={manner} disabled={!mayEdit || busy !== null} onPick={setTones} />}
                    {!chips && (
                        <RowGroup>
                            <Regulators tones={character.tones} positions={manner} disabled={!mayEdit || busy !== null} onPick={(id, at) => setTones({ ...manner, [id]: at })} />
                        </RowGroup>
                    )}
                    {mayEdit && !speaking && <p class="k-ap-small">{c.mannerWithChoice}</p>}
                </Part>
            )}
            {greeting && samples.length === 1 && <p class="k-ap-text">{c.quoted(greeting)}</p>}
            <Samples id={`page:${page.id}`} urls={samples} title={page.title} />
            {text && <p class="k-ap-text">{text}</p>}
            <Folds>
                {permissions.length > 0 && <AccessFold page={page} permissions={permissions} />}
                {showManner && chips && character && (
                    <Fold folds={page.folds} id="tones" icon={KSliders} title={c.fineTuning} sub={c.fineTuningSub}>
                        <RowGroup>
                            <Regulators tones={character.tones} positions={manner} disabled={!mayEdit || busy !== null} onPick={(id, at) => setTones({ ...manner, [id]: at })} />
                        </RowGroup>
                    </Fold>
                )}
                {local && character && who.persona && (
                    <Fold folds={page.folds} id="text" icon={KText} title={t.personaText} sub={speaking && mayEdit ? t.personaSub : c.textAbout}>
                        {speaking && mayEdit ? (
                            <>
                                {active?.edited && <p class="k-ap-small">{c.editedByHand}</p>}
                                <PersonaEditor
                                    label={c.characterText(character.title)}
                                    draft={draft ?? standing}
                                    onDraft={setDraft}
                                    busy={busy === 'text'}
                                    onSave={() =>
                                        void act('text', async () => {
                                            const next = (draft ?? standing).trim();
                                            // A text of one's own stays this character's; an empty one brings the standard back.
                                            who.setPersona(next ? await api.setCharacterText(character.id, next) : await api.setPersonaText(''));
                                            setDraft(null);
                                            return next ? c.savedSpeaks(character.title) : c.textCleared;
                                        })
                                    }
                                />
                            </>
                        ) : standing ? (
                            <>
                                <pre class="k-set-char-pre">{standing}</pre>
                                <p class="k-ap-small">{mayEdit ? c.editOnlySpeaking : c.adminChangesCharacter}</p>
                            </>
                        ) : (
                            <p class="k-ap-small">{c.fullTextLater}</p>
                        )}
                    </Fold>
                )}
                {page.admin && page.view && local && stage !== 'run' && <VersionsFold page={page} />}
                <AboutFold page={page} title={t.aboutCharacter} built={!!character?.builtin} />
            </Folds>
            {removable && (
                <RowGroup>
                    <ActRow
                        icon={KTrash}
                        title={t.remove}
                        danger
                        disabled={!!actions.busy[packageId]}
                        onClick={() =>
                            void actions.remove(packageId, page.title, 'character').then((gone) => {
                                if (!gone) return;
                                page.settled();
                                (onRemoved ?? (entry ? undefined : onClose))?.();
                            })
                        }
                    />
                </RowGroup>
            )}
            <RemovalNote actions={actions} id={packageId} />
            {answers && !speaking && page.here && stage === 'have' && <p class="k-ap-foot">{t.answersOther(plainName(answers.title))}</p>}
        </Frame>
    );
}

/** The package's new text of the character, if the gateway sent it; else the text of its card (persona.presets). */
function updateText(active: ActiveCharacter | null, persona: PersonaInfo | null, id: string): string | null {
    const update = active?.update;
    if (typeof update === 'string') return update;
    if (update && typeof update === 'object' && update.text) return update.text;
    return persona?.presets.find((preset) => preset.id === id)?.text ?? null;
}

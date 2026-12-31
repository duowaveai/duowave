// The models of hearing and voice of a computer (docs/plans/one-interface.md, stage 6; board `SetVoice`): which model
// recognizes speech and which voice answers, with their downloads, choices and restarts. One hook reads and acts
// (`useModels`), and the kit lays it out: the windows «Модели слуха», «Голос ответа» and «Свой голос». Whose they are is
// `at` (far-models.ts): the hub's computer, this one, or another one of the home, asked by its hub.

import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { ApiError, AsrCard, CharactersView, ComputerView, DownloadState, ModelsView, TtsCard, TtsPending, VoiceNeeds, api, can, isTight, needsOf, ownApi, problemOf } from '../api';
import { type DeviceWord, pairOf } from '../device-word';
import { tr } from '../i18n';
import { KUser } from '../kit/icons';
import { Button, Chip, ChipButton, Chips, Note, Progress, Row, RowGroup, SearchField, Select, SkeletonRows, Tile } from '../kit/parts';
import type { CardNote } from '../ui/cards';
import { ask } from '../ui/confirm';
import { needsWhat, useNeedsFlow } from '../ui/needs';
import { MoreMenu, Sheet, WinSection } from '../ui/sheet';
import { sentence } from '../voice/talk-key';
import { onComputer } from '../voice-input';
import { byMode } from '../words';
import { usePanel } from '../shell/context';
import { FAR_EVERY, FAR_MOVES, farApi, farMoves, farReader, type ModelsAt } from './far-models';
import { languageName, localAsrLine, localAsrPercent } from './local-asr';
import { Where } from './set/where';
import { comingOf, fallenOf } from './speech-rows';
import { KPackage, KSound } from './voice-icons';
import { OwnVoiceRows, VoiceStateChip, VoiceWizard, voiceWizardOpen } from './voice-lab';
import '../kit/areas/set-voice.css';

export type ModelsTab = 'voice' | 'recognition';

/** Fewer than this from the bottom of the list: the next cards come. */
const NEAR_BOTTOM_PX = 600;

/** Languages of the voices' registry: a locale's code → the name on the filter. Not in the list: the code itself. */
const LANGUAGES: Record<string, string> = {
    ru: 'Русский',
    en: 'English',
    uk: 'Українська',
    de: 'Deutsch',
    es: 'Español',
    fr: 'Français',
    it: 'Italiano',
    pl: 'Polski',
    pt: 'Português',
    cs: 'Čeština',
    sk: 'Slovenčina',
    nl: 'Nederlands',
    sv: 'Svenska',
    da: 'Dansk',
    fi: 'Suomi',
    nb: 'Norsk',
    no: 'Norsk',
    ro: 'Română',
    hu: 'Magyar',
    el: 'Ελληνικά',
    tr: 'Türkçe',
    ar: 'العربية',
    fa: 'فارسی',
    ka: 'ქართული',
    kk: 'Қазақша',
    bn: 'বাংলা',
    gu: 'ગુજરાતી',
    ha: 'Hausa',
    ne: 'नेपाली',
    sw: 'Kiswahili',
    vi: 'Tiếng Việt',
    zh: '中文',
    yue: '粤语',
    ja: '日本語',
    sr: 'Српски',
    is: 'Íslenska',
    lb: 'Lëtzebuergesch',
    eo: 'Esperanto',
};

/** Piper's quality: the registry's code → its name, from the light to the heavy one. */
const qualities = (): Array<{ id: string; label: string }> => [
    { id: 'x_low', label: tr.models.qualityXLow },
    { id: 'low', label: tr.models.qualityLow },
    { id: 'medium', label: tr.models.qualityMedium },
    { id: 'high', label: tr.models.qualityHigh },
];

const langOf = (locale?: string): string => (locale ? locale.split('_')[0] : '');

/** A note of a row: a hint, a warning one may pass, or the last press's error. */
export function NoteLines({ note }: { note?: CardNote | null }) {
    if (!note) return null;
    return (
        <>
            {note.notice && (
                <p class="k-set-voice-note is-ok" role="status">
                    {note.notice}
                </p>
            )}
            {note.warning && (
                <p class="k-set-voice-note is-warn" role="status">
                    {note.warning}
                </p>
            )}
            {note.error && (
                <p class="k-set-voice-note is-error" role="alert">
                    {note.error}
                </p>
            )}
        </>
    );
}

const hasNote = (note?: CardNote | null): boolean => !!(note?.notice || note?.warning || note?.error);

/** A row's line under its title: the description and the facts after it, without the description's full stop. */
const subLine = (description: string | undefined, meta: string | undefined): string | undefined =>
    [description?.replace(/\.\s*$/, ''), meta].filter(Boolean).join(' · ') || undefined;

/** A voice's download: a bar across its row, or the error. */
function DownloadBar({ download }: { download: DownloadState }) {
    if (download.state === 'error')
        return (
            <p class="k-set-voice-note is-error" role="alert">
                {download.error}
            </p>
        );
    if (download.state === 'done' || download.state === 'canceled') return null;
    const percent = Math.round((download.bytes / Math.max(download.total, 1)) * 100);
    return (
        <>
            <Progress value={percent} label={tr.models.downloadLabel} />
            <p class="k-set-voice-note">{tr.models.percent(percent)}</p>
        </>
    );
}

/** What the models hook gives: the view, its notes and the actions on it. */
export type Models = ReturnType<typeof useModels>;

/**
 * The models of a computer: read every 1.5 seconds while something shows them (`every` sets it), with what each
 * card says of itself and every action of the former screen: choose a voice or a hearing model, download, cancel,
 * delete, restart a server, «нужна модель», «памяти впритык — всё равно». A gateway without own models (the station's
 * build answers 501) is `absent`.
 *
 * `at`: whose they are, the hub's own computer, this one past the pass, or another computer of the home, which its hub
 * asks (far-models.ts): how it can be led now is in `far`. `whole`: every voice of the open registry too. `taken`: what
 * follows a choice of hearing or voice, in the same press; a refusal of it is said where the choice was made. `take`: a
 * far computer gets the work with the choice.
 */
export function useModels({ every, at = 'hub', whole = false, take = false, taken, on = true }: { every?: number; at?: ModelsAt; whole?: boolean; take?: boolean; taken?: () => Promise<void>; on?: boolean } = {}) {
    const farId = typeof at === 'object' ? at.far : null;
    const src = useMemo(() => (farId ? farApi(farId, take) : at === 'own' ? ownApi : api), [farId, at === 'own', take]);
    const [far, setFar] = useState<ComputerView | null>(null);
    const read = useMemo(() => {
        const asked = farId ? farReader(farId, whole) : null;
        return (): Promise<ModelsView | null> => (asked ? asked(setFar) : src.models());
    }, [farId, whole, src]);
    const panel = usePanel();
    const [view, setView] = useState<ModelsView | null>(null);
    const [notes, setNotes] = useState<Record<string, CardNote>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    /** An own voice the gateway answered «памяти впритык» for: the next «выбрать» turns it on anyway. */
    const [tightFor, setTightFor] = useState<string | null>(null);
    const [loadError, setLoadError] = useState<string | null>(null);
    /** A gateway without own models (the station's build answers 501): instead of cards, words. */
    const [absent, setAbsent] = useState<string | null>(null);
    /** «Отменить» at the waiting voice went through (item 68): «отменено» until a new one waits. */
    const [canceled, setCanceled] = useState<{ title: string; stopped: boolean } | null>(null);
    const [characters, setCharacters] = useState<CharactersView | null>(null);
    const isAdmin = can('models.manage');
    const waits = !!view?.ttsPending;
    const activeTts = view?.ttsActive.modelId;
    // A far computer is asked over the home's link: often only while something moves there.
    const period = farId ? (farMoves(view) ? FAR_MOVES : Math.max(every ?? 0, FAR_EVERY)) : (every ?? 1500);

    useEffect(() => {
        let alive = true;
        void api
            .characters()
            .then((fresh) => alive && setCharacters(fresh))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [activeTts, panel.version]);
    useEffect(() => {
        if (waits) setCanceled(null);
    }, [waits]);

    useEffect(() => {
        if (!on) return;
        let alive = true;
        let inFlight = false;
        let id: ReturnType<typeof setInterval> | undefined;
        const refresh = () => {
            if (inFlight) return;
            inFlight = true;
            read()
                .then((fresh) => {
                    if (!alive) return;
                    setView(fresh);
                    setLoadError(null);
                })
                .catch((e) => {
                    if (!alive) return;
                    if (e instanceof ApiError && e.status === 501) {
                        setAbsent(problemOf(e));
                        if (id) clearInterval(id);
                        return;
                    }
                    setLoadError(problemOf(e));
                })
                .finally(() => (inFlight = false));
        };
        void refresh();
        id = setInterval(refresh, period);
        return () => {
            alive = false;
            clearInterval(id);
        };
    }, [period, on, read, panel.version]);

    const say = (id: string, note: CardNote) => setNotes((all) => ({ ...all, [id]: note }));
    const mark = (id: string, on: boolean) => setBusy((all) => ({ ...all, [id]: on }));
    const refreshView = () => void read().then(setView).catch(() => undefined);
    /** The choice went through: what follows it, and the list as it is after both. */
    const after = async () => {
        await taken?.();
        setView(await read());
    };

    /** The card whose model the window «нужна модель» asked about: the outcome goes there. */
    const askedFor = useRef<string | null>(null);
    const needs = useNeedsFlow((message) => {
        if (askedFor.current) say(askedFor.current, { notice: message });
        refreshView();
    }, src);
    /** A voice lacks a model or a file: the window «нужна модель», «Скачать и включить» is the same choice with install. */
    const askModel = (id: string, modelId: string, voiceId: string | undefined, wanted: VoiceNeeds): void => {
        const card = view?.tts.find((entry) => entry.id === id);
        askedFor.current = id;
        say(id, {});
        needs.open({
            who: card?.title ?? modelId,
            needs: wanted,
            ownId: card?.own?.id,
            retry: async ({ install, anyway }) => {
                const answer = await src.activateTts(modelId, voiceId, anyway, install);
                await taken?.();
                return answer;
            },
        });
    };

    /** The mode «Свой» is without Yandex: going back to its voice or hearing is explained first, the second press goes. */
    const guardOwn = (what: 'voice' | 'recognition', id: string, confirm: () => void): void => {
        if (view?.mode !== 'own' || notes[id]?.notice) return confirm();
        say(id, { notice: what === 'voice' ? tr.models.guardVoice : tr.models.guardRecognition });
    };

    /** `install`: its download was agreed to with the press («Скачать 60 МБ»). */
    const activateTts = async (id: string, modelId: string, voiceId?: string, install = false) => {
        if (!isAdmin) return;
        // The gateway already said what the voice lacks: the window at once, without another request.
        const known = view?.tts.find((entry) => entry.id === id);
        if (!install && known?.state === 'needs' && known.needs) return askModel(id, modelId, voiceId, known.needs);
        // An own voice raises the server of its model first: up to a minute.
        say(id, modelId.startsWith('own:') ? { notice: tr.models.loadingVoiceModel } : {});
        mark(id, true);
        try {
            // Alice speaks only where Yandex is: `guardOwn` said so before the second press.
            if (modelId === 'yandex' && view?.mode === 'own') await src.setMode('gateway');
            const { needsRestart, pending } = await src.activateTts(modelId, voiceId, tightFor === id, install);
            setTightFor(null);
            if (pending) say(id, { notice: tr.models.voiceWillEnable });
            else if (farId) say(id, {});
            else if (needsRestart) {
                // The voice is downloaded, but the server does not know it yet: without a restart it is silent or not it.
                say(id, { notice: tr.models.restartingVoiceServer });
                mark('tts-server', true);
                try {
                    await src.restartServer('tts');
                } finally {
                    mark('tts-server', false);
                }
            } else {
                const title = view?.tts.find((entry) => entry.id === id)?.title;
                say(id, { notice: tr.models.speaks(modelId === 'yandex' ? tr.models.speaksAlice : tr.models.quoted(title ?? modelId)) });
            }
            await after();
        } catch (e) {
            // Not a switch but a stop: the voice is not on, and its button becomes «включить всё равно».
            const wanted = needsOf(e);
            if (isTight(e)) {
                setTightFor(id);
                say(id, { warning: tr.models.voiceNotEnabled(problemOf(e)) });
            } else if (wanted) askModel(id, modelId, voiceId, wanted);
            else say(id, { error: problemOf(e) });
        } finally {
            mark(id, false);
        }
    };

    const activateAsr = async (id: string, cardId: string) => {
        if (!isAdmin) return;
        // Yandex's hearing is the whole speaker with Yandex (the mode «Алиса»): ask first rather than take it away silently.
        if (cardId === 'yandex' && !(await ask({ title: tr.models.giveYandexTitle, text: tr.models.giveYandexText, ok: tr.models.giveYandexOk }))) return;
        say(id, {});
        mark(id, true);
        try {
            if (cardId === 'yandex') {
                await src.setMode('relay');
                say(id, { notice: tr.models.speakerGoingToYandex });
            } else {
                const { needsRestart } = await src.activateAsr(cardId);
                if (!farId) say(id, { notice: needsRestart ? tr.models.rememberedRestart : tr.models.working });
            }
            await after();
        } catch (e) {
            say(id, { error: problemOf(e) });
        } finally {
            mark(id, false);
        }
    };

    const install = async (id: string) => {
        if (!isAdmin) return;
        try {
            await src.installVoice(id);
            setView(await read());
        } catch (e) {
            say(id, { error: problemOf(e) });
        }
    };

    /** Stop a download: the half of the file goes with it. */
    const cancel = async (id: string) => {
        try {
            await src.cancelVoice(id);
            setView(await read());
        } catch (e) {
            say(id, { error: problemOf(e) });
        }
    };

    /** Delete a downloaded voice that does not speak now; ask first: it would have to be downloaded again. */
    const uninstall = async (id: string) => {
        if (!isAdmin) return;
        const yes = await ask({ title: tr.models.uninstallTitle, text: tr.models.uninstallText, ok: tr.models.uninstallOk, danger: true });
        if (!yes) return;
        mark(id, true);
        try {
            await src.uninstallVoice(id);
            const next = await read();
            // A server that reads its voices itself forgot this one already; an old one forgets after a restart.
            const still = next?.tts.find((card) => card.id === id)?.loaded;
            say(id, { notice: still ? tr.models.removedRestart : tr.models.removed });
            setView(next);
        } catch (e) {
            say(id, { error: problemOf(e) });
        } finally {
            mark(id, false);
        }
    };

    /** Restart a server: the button stands in the card that asked for it. */
    const restart = async (id: string, which: 'asr' | 'tts') => {
        if (!isAdmin) return;
        mark(`${which}-server`, true);
        say(id, { notice: which === 'asr' ? tr.models.restartingAsr : tr.models.restartingTts });
        try {
            await src.restartServer(which);
            setView(await read());
        } catch (e) {
            say(id, { error: problemOf(e) });
        } finally {
            mark(`${which}-server`, false);
        }
    };

    /** «Отменить» at the waiting voice: the gateway also stops the task it waited for (the model's download). */
    const cancelPending = async (title: string) => {
        const answer = await src.cancelTtsPending();
        setCanceled({ title, stopped: !!answer?.stopped });
    };

    /** Who answers now and their voice's card: for «Вернуть голос персонажа». */
    const now = characters?.characters.find((character) => character.id === characters.active?.id);
    const speaker = now?.voice?.cardId ? { title: now.title, cardId: now.voice.cardId } : null;
    /** A character voice's sample (the character's greeting): to listen before choosing. */
    const sampleOf = (cardId: string): string | null => characters?.characters.find((character) => character.voice?.cardId === cardId)?.samples?.[0]?.url ?? null;

    /** What waits for a far computer that sleeps is called off. */
    const callOff = async (what: 'hearing' | 'voice') => {
        if (!farId) return;
        try {
            await api.callOffComputer(farId, what);
            setView(await read());
        } catch (e) {
            say(what, { error: problemOf(e) });
        }
    };

    return {
        view,
        at,
        /** Another computer of the home: how it can be led now, and what waits for it. */
        far,
        isFar: !!farId,
        // The mode «Алиса» is the home's: a computer that only helps has a mode of its own, and it says nothing of its models.
        relays: at === 'hub' && panel.role.role !== 'helper' && view?.mode === 'relay',
        callOff,
        absent,
        loadError,
        notes,
        busy,
        tightFor,
        canceled,
        speaker,
        sampleOf,
        isAdmin,
        needs,
        say,
        refreshView,
        guardOwn,
        activateTts,
        activateAsr,
        install,
        cancel,
        uninstall,
        restart,
        cancelPending,
        /** The gateway these models are at: the home's, or this computer's own. */
        api: src,
    };
}

/**
 * A voice that waits for its model or file («Скачать и включить»): it installs; memory tight, «всё равно?»; it failed,
 * once more. «Отменить» forgets the pending choice (DELETE /api/v1/models/tts/pending). `row`: under the voice's own row
 * in place of a section, for one that stopped on its way.
 */
export function PendingVoice({ m, pending, title, row = false }: { m: Models; pending: TtsPending; title: string; row?: boolean }) {
    const t = tr.models;
    const [busy, setBusy] = useState<'cancel' | 'anyway' | 'retry' | null>(null);
    const [error, setError] = useState<string | null>(null);
    const run = async (what: 'cancel' | 'anyway' | 'retry', action: () => Promise<unknown>) => {
        setBusy(what);
        setError(null);
        try {
            await action();
            m.refreshView();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const voiceId = pending.voiceId ?? undefined;
    // What it waits for: the gateway says it in waitFor; needs is the way for an older answer.
    const kind = pending.waitFor?.kind ?? pending.needs?.kind ?? 'engine';
    const what = pending.needs ? needsWhat(pending.needs) : kind === 'file' ? t.whatVoice : kind === 'imprint' ? t.whatImprint : t.whatModel;
    const size = row ? ('sm' as const) : undefined;
    const said =
        pending.state === 'tight'
            ? t.pendingTight(title, pending.reason ?? '')
            : pending.state === 'failed'
              ? t.pendingFailed(kind === 'file' ? t.verbDownload : kind === 'imprint' ? t.verbImprint : t.verbInstall, what, pending.reason ?? '')
              : kind === 'file'
                ? t.pendingDownloading(what, title)
                : t.pendingInstalling(what, title);
    const rest = (
        <>
            {/* Megabytes and speed (item 66), or the program's last line on a failure (item 68). */}
            {pending.detail && <p class="k-set-voice-note">{pending.detail}</p>}
            {error && (
                <p class="k-set-voice-note is-error" role="alert">
                    {error}
                </p>
            )}
            {m.isAdmin && (
                <div class="k-chips">
                    {pending.state === 'tight' && (
                        <Button size={size} kind={row ? undefined : 'dark'} busy={busy === 'anyway'} disabled={!!busy} onClick={() => void run('anyway', () => m.api.activateTts(pending.modelId, voiceId, true))}>
                            {t.enableAnyway}
                        </Button>
                    )}
                    {pending.state === 'failed' && (
                        <Button size={size} kind={row ? undefined : 'dark'} busy={busy === 'retry'} disabled={!!busy} onClick={() => void run('retry', () => m.api.activateTts(pending.modelId, voiceId, false, true))}>
                            {t.tryAgain}
                        </Button>
                    )}
                    <Button size={size} kind={row ? 'ghost' : undefined} busy={busy === 'cancel'} disabled={!!busy} onClick={() => void run('cancel', () => m.cancelPending(title))}>
                        {t.cancelUpper}
                    </Button>
                </div>
            )}
        </>
    );
    if (row)
        return (
            <div class="k-set-voice-under">
                <p class={`k-set-voice-note ${pending.state === 'failed' ? 'is-error' : 'is-warn'}`} role="alert">
                    {said}
                </p>
                {rest}
            </div>
        );
    return (
        <WinSection title={t.pendingTitle} aside={t.quoted(title)}>
            <Note tone={pending.state === 'tight' || pending.state === 'failed' ? 'warn' : undefined}>{said}</Note>
            {pending.state !== 'tight' && pending.state !== 'failed' && pending.progress !== undefined && <Progress value={pending.progress} label={t.installProgress(title)} />}
            {rest}
        </WinSection>
    );
}

/**
 * What stands over the lists of another computer: that it sleeps, or why it cannot be led from here. `lists`: its lists are
 * known, so what is chosen now waits for it.
 */
export function FarNote({ m, word, lists = true }: { m: Models; word: DeviceWord; lists?: boolean }) {
    const s = tr.setPages.speech;
    const far = m.far;
    if (!far || far.state === 'up') return null;
    if (far.state === 'away') return lists ? <Where at="all" asleep={word} /> : <Note>{pairOf(s.asleepUnknown, word)}</Note>;
    return <Note tone="warn">{far.state === 'older' ? pairOf(s.olderComputer, word) : (far.why ?? tr.helpers.stateOff)}</Note>;
}

/** The lists of a computer are not here yet, or will not be: why. */
function NoLists({ m, word, rows }: { m: Models; word: DeviceWord; rows: number }) {
    if (m.loadError) return <Note tone="danger">{m.loadError}</Note>;
    if (m.far) return <FarNote m={m} word={word} lists={false} />;
    return <SkeletonRows rows={rows} label={tr.models.readingCatalog} />;
}

/** The models of hearing: what works now (or waits for a restart), the advised ones for the home's language, the rest. */
export function HearingList({ m, word = 'computer' }: { m: Models; word?: DeviceWord }) {
    const t = tr.models;
    const [browse, setBrowse] = useState(false);
    const view = m.view;
    if (m.absent) return <Note>{t.absentAsrNote}</Note>;
    if (!view) return <NoLists m={m} word={word} rows={3} />;
    const local = view.localAsr;
    // Chosen while it slept: the hub gives it once the computer is back.
    const waits = m.far?.waits.hearing;
    // GigaAM v4 is advised (on a computer its RNNT; v3 CTC stays, v4 CTC has no GGUF). A gateway without the mark: at least the badge.
    const advised = (card: AsrCard): boolean => card.recommended ?? card.badge === 'рекомендуем';
    // The mode «Микрофон»: Yandex's hearing is the speaker with Yandex, it is not here (an older base could keep it).
    const asrCards = onComputer() || m.at !== 'hub' ? view.asr.filter((card) => card.id !== 'yandex') : view.asr;
    const currentAsr = asrCards.filter((card) => card.active || card.pending);
    const advisedAsr = asrCards.filter((card) => advised(card) && !currentAsr.includes(card));
    const otherAsr = asrCards.filter((card) => !advised(card) && !currentAsr.includes(card));
    // A hearing model by its name (as the gateway calls them): the card's title, else the name itself.
    const asrTitle = (model: string | null | undefined): string => view.asr.find((card) => card.model === model)?.title ?? model ?? '';
    // The model the home's language asks for: none here knows it.
    const neededAsr = local?.needs ? view.asr.find((card) => card.model === local.needs) : undefined;
    // Of a computer that sleeps only what is chosen there is known, not how it works.
    const status = m.far && m.far.state !== 'up' ? undefined : m.relays ? t.hearingRelay : local ? localAsrLine(local) : view.asrLoaded ? t.hearingWorking(view.asrLoaded) : t.serverSilent;

    /** One hearing model: works, waits for a restart, or «Включить». On this computer the chosen model downloads (its
     * size is on the row) and stands up by itself; models without a GGUF file run only on a server. */
    const asrRow = (card: AsrCard) => {
        const note = m.notes[card.id];
        const meta = card.local?.runsHere && !card.local.installed ? [card.license, t.downloadsSize(Math.round(card.local.size / 1_000_000))].filter(Boolean).join(' · ') : card.license;
        const waiting = waits?.model === card.id ? waits : undefined;
        const end = waiting ? (
            m.isAdmin && (
                <Button size="sm" kind="ghost" onClick={() => void m.callOff('hearing')}>
                    {t.cancelUpper}
                </Button>
            )
        ) : card.active ? (
            <Chip tone="ok">{t.pillWorking}</Chip>
        ) : card.local && !card.local.runsHere && card.id !== 'yandex' ? (
            <Chip tone="outline">{t.onlyOnServer}</Chip>
        ) : card.pending && local ? (
            <Chip tone="outline">{local.phase === 'downloading' ? t.percent(Math.round(localAsrPercent(local))) : local.phase === 'failed' ? t.didNotStart : t.loadingPill}</Chip>
        ) : card.pending ? (
            view.canRestart ? (
                <Button size="sm" busy={m.busy['asr-server'] || view.restarting === 'asr'} onClick={() => void m.restart(card.id, 'asr')}>
                    {t.restart}
                </Button>
            ) : (
                <Chip tone="outline">{t.afterServerRestart}</Chip>
            )
        ) : m.isAdmin ? (
            <Button
                size="sm"
                busy={m.busy[card.id]}
                onClick={() => (view.mode === 'own' && card.id === 'yandex' ? m.guardOwn('recognition', card.id, () => void m.activateAsr(card.id, card.id)) : void m.activateAsr(card.id, card.id))}
            >
                {t.enable}
            </Button>
        ) : null;
        const onlyServer = card.local && !card.local.runsHere && card.id !== 'yandex';
        return (
            <div key={card.id}>
                <Row
                    icon={
                        <Tile>
                            <KPackage size={16} />
                        </Tile>
                    }
                    title={card.title}
                    sub={waiting ? (waiting.why ?? pairOf(tr.setPages.speech.waits, word)) : subLine(card.description, meta)}
                    value={card.badge ? <Chip>{card.badge}</Chip> : undefined}
                    end={end || undefined}
                />
                {(hasNote(note) || onlyServer) && (
                    <div class="k-set-voice-under">
                        {onlyServer && <p class="k-set-voice-note">{t.onlyOnServerHint}</p>}
                        <NoteLines note={note} />
                    </div>
                )}
            </div>
        );
    };

    return (
        <>
            <FarNote m={m} word={word} />
            <WinSection title={t.hearingTitle} aside={status}>
                {local?.phase === 'downloading' && <Progress value={localAsrPercent(local)} label={t.recognitionModel} />}
                {local && (local.phase === 'failed' || local.gpuFailed) && (
                    <Note tone={local.phase === 'failed' ? 'danger' : 'warn'}>
                        {local.phase === 'failed' ? (local.error ?? t.recognitionNotStarted) : t.gpuFailedCpu}
                    </Note>
                )}
                {local && (local.phase === 'failed' || local.gpuFailed) && m.isAdmin && !m.isFar && (
                    <div class="k-chips">
                        <Button kind="dark" busy={m.busy['asr-server'] || view.restarting === 'asr'} onClick={() => void m.restart('local-asr', 'asr')}>
                            {t.retry}
                        </Button>
                    </div>
                )}
                <NoteLines note={m.notes['local-asr']} />
                {local?.language && (local.needs || local.insteadOf) && (
                    // The home's language: a model that does not know it gave way to one that does — or there is no such
                    // model here, and the person downloads it (the gateway downloads nothing for them).
                    <Note>
                        {local.needs
                            ? t.languageNeeds(languageName(local.language), asrTitle(local.serving ?? local.model), asrTitle(local.needs))
                            : t.languageInstead(languageName(local.language), asrTitle(local.serving ?? local.model), asrTitle(local.insteadOf))}
                    </Note>
                )}
                {neededAsr && m.isAdmin && !neededAsr.pending && local?.language && local.needs && (
                    <div class="k-chips">
                        <Button kind="dark" busy={m.busy[neededAsr.id]} onClick={() => void m.activateAsr(neededAsr.id, neededAsr.id)}>
                            {neededAsr.local?.size ? t.languageFetchSize(Math.round(neededAsr.local.size / 1_000_000)) : t.languageFetch}
                        </Button>
                    </div>
                )}
                {currentAsr.length > 0 && <RowGroup>{currentAsr.map(asrRow)}</RowGroup>}
            </WinSection>
            {advisedAsr.length > 0 && (
                <WinSection title={t.advisedTitle} aside={t.advisedAbout}>
                    <RowGroup>{advisedAsr.map(asrRow)}</RowGroup>
                </WinSection>
            )}
            {otherAsr.length > 0 && (
                <WinSection
                    title={t.moreModelsHeader(otherAsr.length)}
                    aside={
                        <Button size="sm" kind="ghost" aria-expanded={browse} onClick={() => setBrowse(!browse)}>
                            {browse ? t.collapse : t.show}
                        </Button>
                    }
                >
                    {browse && <RowGroup>{otherAsr.map(asrRow)}</RowGroup>}
                </WinSection>
            )}
            {!m.isAdmin && <p class="k-set-voice-note">{t.adminOnly}</p>}
        </>
    );
}

/** One voice row: Alice's, an advised one or one of the registry, with its controls on the right. */
function VoiceRow({ m, card, word }: { m: Models; card: TtsCard; word: DeviceWord }) {
    const t = tr.models;
    const view = m.view!;
    const waits = m.far?.waits.voice;
    const waiting = waits?.model === card.id ? waits : undefined;
    const download = view.downloads.find((entry) => entry.id === card.id);
    const note = m.notes[card.id];
    const downloading = download?.state === 'downloading';
    // Chosen, and its server is still on its way or did not start: it is not the one that speaks yet.
    const coming = card.active ? comingOf(view, 'voice') : null;
    const comes = coming?.id === card.id ? coming : undefined;
    const fell = card.active ? fallenOf(view) : null;
    // A download is shown once: the bar under the row with its share and «Отмена» at the right, no chip and no
    // second share on the button.
    const value = comes ? (
        <Chip tone="outline">{comes.percent === undefined ? t.loadingPill : t.percent(comes.percent)}</Chip>
    ) : fell ? (
        <Chip tone="warn">{t.voiceDidNotStart}</Chip>
    ) : card.active ? (
        <Chip tone="ok">{card.engine === 'yandex' ? t.pillAliceVoice : t.speakingNow}</Chip>
    ) : downloading ? null : (
        <VoiceStateChip voice={card} />
    );
    // Size and license: a person should see what they take (Piper's voices differ in both).
    const meta = [card.size, card.license].filter(Boolean).join(' · ');
    let end: preact.ComponentChildren = null;
    if (waiting) {
        end = m.isAdmin && (
            <Button size="sm" kind="ghost" onClick={() => void m.callOff('voice')}>
                {t.cancelUpper}
            </Button>
        );
    } else if (card.state === 'unsupported' && !card.active) end = null;
    else if (m.isFar) {
        // Another computer takes a voice with the choice of it: nothing is downloaded there alone, or deleted from here.
        if (!card.active && m.isAdmin && card.state !== 'installing')
            end = (
                <Button size="sm" busy={m.busy[card.id]} onClick={() => void m.activateTts(card.id, card.id, undefined, !card.installed)}>
                    {card.installed ? t.choose : tr.setPages.speech.downloadSize(card.size ?? '')}
                </Button>
            );
    } else if (card.engine === 'yandex') {
        if (!card.active && m.isAdmin)
            end = (
                <Button
                    size="sm"
                    busy={m.busy[card.id]}
                    onClick={() => (view.mode === 'own' ? m.guardOwn('voice', card.id, () => void m.activateTts(card.id, 'yandex')) : void m.activateTts(card.id, 'yandex'))}
                >
                    {t.yandexVoice}
                </Button>
            );
    } else if (!card.installed) {
        end = m.isAdmin && (
            <>
                {!downloading && (
                    <Button size="sm" onClick={() => void m.install(card.id)}>
                        {card.downloadable ? t.download : t.manualFile}
                    </Button>
                )}
                {downloading && (
                    <Button size="sm" kind="ghost" onClick={() => void m.cancel(card.id)}>
                        {t.cancel}
                    </Button>
                )}
                {/* The voice knows what it lacks: «Выбрать» opens «скачать и включить». */}
                {card.state === 'needs' && card.needs && card.downloadable && !downloading && (
                    <Button size="sm" busy={m.busy[card.id]} onClick={() => void m.activateTts(card.id, card.id)}>
                        {t.choose}
                    </Button>
                )}
            </>
        );
    } else if (comes || fell) {
        // The section of its server in this window says how far it is, and has «Повторить».
        end = null;
    } else if (!card.loaded && (view.ttsUp || card.active)) {
        // The file is here, but the server has not loaded it yet (downloaded after it started): without a restart it
        // would be silent or not it. Of a server that is down nothing is loaded: there a choice starts it.
        end = m.isAdmin && (
            <>
                {view.canRestart ? (
                    <Button size="sm" busy={m.busy['tts-server'] || view.restarting === 'tts'} onClick={() => void m.restart(card.id, 'tts')}>
                        {t.restart}
                    </Button>
                ) : (
                    <Chip tone="outline">{t.afterServerRestart}</Chip>
                )}
                <MoreMenu title={card.title} items={[{ label: t.delete, act: () => void m.uninstall(card.id), danger: true }]} />
            </>
        );
    } else if (!card.active && m.isAdmin) {
        end = (
            <>
                {card.voices.length < 2 && (
                    <Button size="sm" busy={m.busy[card.id]} onClick={() => void m.activateTts(card.id, card.id)}>
                        {t.choose}
                    </Button>
                )}
                <MoreMenu title={card.title} items={[{ label: t.delete, act: () => void m.uninstall(card.id), danger: true }]} />
            </>
        );
    }
    // Several voices in one model (Silero, Pokka, GigaEdge, Supertonic): each is a chip.
    const several = card.installed && card.voices.length > 1;
    const installing = !download && card.state === 'installing' && card.progress !== undefined;
    const reason = card.reason && card.state !== 'ready';
    // Another computer has no such section here.
    const why = m.isFar ? fell?.why : undefined;
    return (
        <div>
            <Row
                icon={
                    <Tile>
                        <KSound size={16} />
                    </Tile>
                }
                title={card.title}
                sub={waiting ? (waiting.why ?? pairOf(tr.setPages.speech.waits, word)) : subLine(card.description, meta)}
                value={value}
                end={end || undefined}
            />
            {(several || (download && download.state !== 'done') || installing || reason || why || hasNote(note)) && (
                <div class="k-set-voice-under">
                    {several && (
                        <Chips label={card.title}>
                            {card.voices.map((voice) => (
                                <ChipButton key={voice.id} selected={card.active && view.ttsActive.voiceId === voice.id} disabled={!m.isAdmin} onClick={() => void m.activateTts(card.id, card.id, voice.id)}>
                                    {voice.name}
                                </ChipButton>
                            ))}
                        </Chips>
                    )}
                    {download && download.state !== 'done' && <DownloadBar download={download} />}
                    {installing && <Progress value={card.progress} label={t.installProgress(card.title)} />}
                    {reason && <p class="k-set-voice-note">{card.reason}</p>}
                    {why && <p class="k-set-voice-note is-error">{sentence(why)}</p>}
                    <NoteLines note={note} />
                </div>
            )}
        </div>
    );
}

/**
 * The voices: the characters' (they come with the character), the own ones (in their own window when `onOwn` is given,
 * otherwise here), Alice's on a speaker, the ready ones (Silero, Piper: advised and downloaded, the whole open registry
 * behind «Ещё голоса» with filters and scrolling), the cloud voices for apps. `page` — in «Голос и слух»: the waiting
 * voice stands on the page, and the characters' and the own voices come first.
 */
export function VoicesList({ m, word = 'computer', page = false, onOwn }: { m: Models; word?: DeviceWord; page?: boolean; onOwn?: () => void }) {
    const t = tr.models;
    const [limit, setLimit] = useState(8);
    const [filter, setFilter] = useState('');
    const [language, setLanguage] = useState<string>('');
    const [quality, setQuality] = useState<string>('');
    const [browse, setBrowse] = useState(false);
    // The wizard of the own voice was open before the page was drawn again: it is open now too (voice-lab.tsx, item 36).
    // With `onOwn` the wizard belongs to the window «Свой голос»: two of them must never open at once.
    const [wizard, setWizard] = useState(() => !onOwn && voiceWizardOpen());

    // Endless scrolling: the tail of the list is seen, the next portion of cards comes. The sensor is made anew on every
    // render, so the subscription is a callback ref that binds itself again.
    const tailObserver = useRef<IntersectionObserver | null>(null);
    const observeTail = (node: HTMLParagraphElement | null): void => {
        tailObserver.current?.disconnect();
        if (!node) return;
        const observer = new IntersectionObserver(
            (entries) => {
                if (entries.some((entry) => entry.isIntersecting)) setLimit((l) => l + 8);
            },
            { rootMargin: `${NEAR_BOTTOM_PX}px` },
        );
        observer.observe(node);
        tailObserver.current = observer;
    };

    if (m.absent) return <Note>{t.absentVoiceNote}</Note>;
    const view = m.view;
    if (!view) return <NoLists m={m} word={word} rows={4} />;

    const needle = filter.trim().toLowerCase();
    // The voices under the filters: language and quality from the selects, the text by name, description and language.
    const voiceMatches = (card: TtsCard): boolean => {
        const code = langOf(card.locale);
        if (language && code !== language) return false;
        if (quality && card.quality !== quality) return false;
        if (!needle) return true;
        return `${card.title} ${card.description} ${card.voice ?? ''} ${LANGUAGES[code] ?? ''}`.toLowerCase().includes(needle);
    };
    // Alice's voice and hearing are the speaker's, never a computer's own.
    const yandexCard = onComputer() || m.at !== 'hub' ? undefined : view.tts.find((card) => card.engine === 'yandex');
    const ownCards = view.tts.filter((card) => card.group === 'own');
    // The characters' voices are voices too, and can be chosen (finding 11 of the 19.11 test). The gateway sends them
    // with the group «character».
    const characterCards = view.tts.filter((card) => card.group === 'character');
    // For the home's language first; the rest of the ready ones after them.
    const languageCards = view.tts.filter((card) => card.recommended);
    const recommendedCards = view.tts.filter((card) => card.source === 'builtin' && !card.recommended);
    const downloadedCards = view.tts.filter((card) => card.source === 'registry' && card.installed && !card.recommended);
    const registryRest = view.tts.filter((card) => card.source === 'registry' && !card.installed && !card.recommended);
    const moreAll = registryRest.filter(voiceMatches);
    const more = moreAll.slice(0, limit);
    const pending = view.ttsPending;
    const pendingTitle = pending ? (pending.title ?? view.tts.find((card) => card.id === pending.modelId)?.title ?? pending.modelId) : '';
    // The voice of who answers now, and whether an own one sounds instead: then «Вернуть голос персонажа» in one press.
    const speakerCard = characterCards.find((card) => card.id === m.speaker?.cardId);
    const onTop = ownCards.find((card) => card.active);

    // The languages the catalog has: Russian and English first, then by the number of voices.
    const languageCounts = new Map<string, number>();
    for (const card of view.tts) {
        const code = langOf(card.locale);
        if (code) languageCounts.set(code, (languageCounts.get(code) ?? 0) + 1);
    }
    const weight = (code: string): number => (code === 'ru' ? 0 : code === 'en' ? 1 : 2);
    const languages = [...languageCounts.entries()].sort((a, b) => weight(a[0]) - weight(b[0]) || b[1] - a[1] || a[0].localeCompare(b[0]));
    // The qualities there are with the chosen language.
    const qualityOptions = qualities().filter((entry) => view.tts.some((card) => card.quality === entry.id && (!language || langOf(card.locale) === language)));

    const characterVoices = characterCards.length > 0 && (
        <WinSection title={t.characterVoicesTitle}>
            {onTop && speakerCard && m.speaker && <Note>{t.ownOnTop(onTop.title, m.speaker.title)}</Note>}
            {onTop && speakerCard && m.speaker && m.isAdmin && (
                <div class="k-chips">
                    <Button kind="dark" busy={m.busy[speakerCard.id]} onClick={() => void m.activateTts(speakerCard.id, speakerCard.id)}>
                        {t.backToCharacter}
                    </Button>
                </div>
            )}
            <OwnVoiceRows
                cards={characterCards}
                isAdmin={m.isAdmin}
                notes={m.notes}
                busy={m.busy}
                onActivate={(cardId) => void m.activateTts(cardId, cardId)}
                tightFor={m.tightFor}
                onChanged={m.refreshView}
                sampleOf={(card) => {
                    const url = m.sampleOf(card.id);
                    return url ? () => m.api.media(url) : null;
                }}
                fixed
                at={m.api}
            />
        </WinSection>
    );
    const ownChosen = ownCards.find((card) => card.active);
    // «Свой голос»: in «Голос и слух» a row to its own window; on the computer's page the list itself.
    const ownVoices = onOwn ? (
        <WinSection title={tr.voiceLab.ownVoice}>
            <RowGroup>
                <Row
                    icon={
                        <Tile>
                            <KUser size={16} />
                        </Tile>
                    }
                    title={tr.voiceLab.ownVoice}
                    sub={ownCards.length ? tr.voiceHome.ownCount(ownCards.length) : tr.voiceHome.ownRowSub}
                    value={ownChosen ? <Chip tone="ok">{tr.voiceLab.speaksNow}</Chip> : undefined}
                    onClick={onOwn}
                />
            </RowGroup>
        </WinSection>
    ) : (
        <OwnVoicesPart m={m} onRecord={() => setWizard(true)} />
    );

    return (
        <>
            <FarNote m={m} word={word} />
            {pending && <PendingVoice m={m} pending={pending} title={pendingTitle} />}
            {languageCards.length > 0 && (
                <WinSection title={t.languageVoices} aside={t.languageVoicesAbout}>
                    <RowGroup>
                        {languageCards.map((card) => (
                            <VoiceRow key={card.id} m={m} card={card} word={word} />
                        ))}
                    </RowGroup>
                </WinSection>
            )}
            {page && characterVoices}
            {page && ownVoices}
            {!pending && !page && m.canceled && <Note>{m.canceled.stopped ? t.canceledStopped(m.canceled.title) : t.canceled(m.canceled.title)}</Note>}
            {!m.isFar && view.ttsManaged && ['installing', 'starting', 'failed'].includes(view.ttsManaged.phase) && (
                // The server of the own voice the app keeps: installing, starting or fallen.
                <WinSection
                    title={t.ownVoiceServerLabel}
                    aside={view.ttsManaged.phase === 'installing' ? (view.ttsManaged.stage ?? t.installing) : view.ttsManaged.phase === 'starting' ? t.startingServer : t.serverNotWorking}
                >
                    {view.ttsManaged.phase === 'installing' && <Progress value={view.ttsManaged.percent} label={t.ownVoiceInstall} />}
                    {view.ttsManaged.phase === 'failed' && <Note tone="danger">{view.ttsManaged.error ?? t.serverNotStarted}</Note>}
                    {view.ttsManaged.phase === 'failed' && m.isAdmin && (
                        <div class="k-chips">
                            <Button kind="dark" busy={m.busy['tts-server'] || view.restarting === 'tts'} onClick={() => void m.restart('tts-managed', 'tts')}>
                                {t.retry}
                            </Button>
                        </div>
                    )}
                    <NoteLines note={m.notes['tts-managed']} />
                </WinSection>
            )}
            {(yandexCard || m.relays) && (
                <WinSection title={byMode(t.voiceAriaSpeaker, t.voiceAriaComputer)} aside={m.relays ? t.voiceRelay : undefined}>
                    {yandexCard && (
                        <RowGroup>
                            <VoiceRow m={m} card={yandexCard} word={word} />
                        </RowGroup>
                    )}
                    {m.relays && <Note>{t.relayNote}</Note>}
                </WinSection>
            )}
            {!page && characterVoices}
            {!page && ownVoices}
            <WinSection title={t.readyVoices} aside={t.readyVoicesAbout}>
                <p class="k-set-voice-note">{view.speaking === 'own' && !view.ttsUp && !comingOf(view, 'voice') ? t.voiceServerSilent : t.readyVoicesNote}</p>
                <RowGroup>
                    {[...recommendedCards, ...downloadedCards].map((card) => (
                        <VoiceRow key={card.id} m={m} card={card} word={word} />
                    ))}
                </RowGroup>
            </WinSection>
            {registryRest.length > 0 && (
                <WinSection
                    title={t.moreVoicesHeader(registryRest.length)}
                    aside={
                        <Button
                            size="sm"
                            kind="ghost"
                            aria-expanded={browse}
                            onClick={() => {
                                setBrowse(!browse);
                                setLimit(8);
                            }}
                        >
                            {browse ? t.collapse : t.show}
                        </Button>
                    }
                >
                    {browse && (
                        <>
                            <div class="k-set-voice-filters">
                                {languages.length > 1 && (
                                    <Select
                                        aria-label={t.language}
                                        value={language}
                                        onChange={(event) => {
                                            setLanguage((event.target as HTMLSelectElement).value);
                                            setLimit(8);
                                        }}
                                    >
                                        <option value="">{t.allLanguages}</option>
                                        {languages.map(([code, count]) => (
                                            <option key={code} value={code}>
                                                {`${LANGUAGES[code] ?? code.toUpperCase()} · ${count}`}
                                            </option>
                                        ))}
                                    </Select>
                                )}
                                {qualityOptions.length > 1 && (
                                    <Select
                                        aria-label={t.quality}
                                        value={quality}
                                        onChange={(event) => {
                                            setQuality((event.target as HTMLSelectElement).value);
                                            setLimit(8);
                                        }}
                                    >
                                        <option value="">{t.anyQuality}</option>
                                        {qualityOptions.map((entry) => (
                                            <option key={entry.id} value={entry.id}>
                                                {entry.label}
                                            </option>
                                        ))}
                                    </Select>
                                )}
                                <SearchField
                                    value={filter}
                                    label={t.searchLabel}
                                    placeholder={t.searchPlaceholder}
                                    onInput={(value) => {
                                        setFilter(value);
                                        setLimit(8);
                                    }}
                                />
                            </div>
                            {more.length > 0 && (
                                <RowGroup>
                                    {more.map((card) => (
                                        <VoiceRow key={card.id} m={m} card={card} word={word} />
                                    ))}
                                </RowGroup>
                            )}
                            {more.length < moreAll.length && (
                                <p ref={observeTail} class="k-set-voice-note">
                                    {t.scrollMore(moreAll.length - more.length)}
                                </p>
                            )}
                            {moreAll.length === 0 && <p class="k-set-voice-note">{t.nothingFound}</p>}
                        </>
                    )}
                </WinSection>
            )}
            {!m.isAdmin && <p class="k-set-voice-note">{t.adminOnly}</p>}
            {!view.ownVoiceServer && <p class="k-set-voice-note">{byMode(t.noOwnServerSpeaker, t.noOwnServerComputer)}</p>}
            {wizard && (
                <VoiceWizard
                    at={m.api}
                    onClose={() => {
                        setWizard(false);
                        m.refreshView();
                    }}
                />
            )}
            {m.needs.dialog}
        </>
    );
}

/** «Свой голос»: what it is, «Создать свой голос», and the own voices taken here. */
function OwnVoicesPart({ m, onRecord }: { m: Models; onRecord: () => void }) {
    const view = m.view;
    const ownCards = view?.tts.filter((card) => card.group === 'own') ?? [];
    if (m.isFar && ownCards.length === 0) return null;
    return (
        <WinSection
            title={tr.voiceLab.ownVoice}
            aside={
                m.isAdmin &&
                !m.isFar && (
                    <Button size="sm" kind="ghost" onClick={onRecord}>
                        {tr.voiceHome.ownCreate}
                    </Button>
                )
            }
        >
            <p class="k-set-voice-note">{ownCards.length ? tr.voiceLab.hasOwnAbout : byMode(tr.voiceLab.noOwnAboutSpeaker, tr.voiceLab.noOwnAboutVoice)}</p>
            <OwnVoiceRows
                cards={ownCards}
                isAdmin={m.isAdmin}
                notes={m.notes}
                busy={m.busy}
                onActivate={(cardId) => void m.activateTts(cardId, cardId)}
                tightFor={m.tightFor}
                onChanged={m.refreshView}
                onRecord={onRecord}
                fixed={m.isFar}
                at={m.api}
            />
        </WinSection>
    );
}

/** Whose lists a window shows, and what a choice in it does (`useModels`). `word`: what that computer is called; `name`: its name. */
interface ListsOf {
    at?: ModelsAt;
    word?: DeviceWord;
    name?: string;
    take?: boolean;
    taken?: () => Promise<void>;
    onClose: () => void;
}

/** The window «Модели слуха»: every model of hearing a computer can run. */
export function HearingModelsWindow({ at, word, name, take, taken, onClose }: ListsOf) {
    const m = useModels({ at, take, taken });
    return (
        <Sheet title={tr.models.hearingWindow} about={name ? tr.models.hearingWindowOf(name) : tr.models.hearingWindowAbout} icon={<KPackage size={20} />} onClose={onClose}>
            <HearingList m={m} word={word} />
            {m.needs.dialog}
        </Sheet>
    );
}

/**
 * The window «Голос ответа»: every voice a computer can answer with, those of the home's language on top; the own ones open
 * their window, which takes this one's place. Another computer's own voices are only chosen: they are made at it.
 */
export function VoicesWindow({ at, word, name, take, taken, onClose }: ListsOf) {
    const m = useModels({ at, whole: true, take, taken });
    const [ownVoice, setOwnVoice] = useState(false);
    return (
        <>
            <Sheet title={tr.models.voicesWindow} about={name ? tr.models.voicesWindowOf(name) : tr.models.voicesWindowAbout} icon={<KSound size={20} />} onClose={onClose}>
                <VoicesList m={m} word={word} page onOwn={m.isFar ? undefined : () => setOwnVoice(true)} />
            </Sheet>
            {ownVoice && <OwnVoiceWindow at={at} taken={taken} onClose={() => setOwnVoice(false)} />}
        </>
    );
}

/** The window «Свой голос»: the own voices taken here, choose and listen, and «Создать свой голос» opens the wizard. */
export function OwnVoiceWindow({ at, taken, onClose }: Pick<ListsOf, 'at' | 'taken' | 'onClose'>) {
    const m = useModels({ at, taken });
    const [wizard, setWizard] = useState(voiceWizardOpen);
    const ownCards = m.view?.tts.filter((card) => card.group === 'own') ?? [];
    return (
        <>
            <Sheet
                title={tr.voiceLab.ownVoice}
                about={tr.voiceHome.ownRowSub}
                icon={<KUser size={20} />}
                onClose={onClose}
                footer={
                    m.isAdmin &&
                    !m.absent && (
                        <>
                            <span class="k-win-grow" />
                            <Button kind="dark" onClick={() => setWizard(true)}>
                                {tr.voiceHome.ownCreate}
                            </Button>
                        </>
                    )
                }
            >
                {m.absent ? (
                    <Note>{`${tr.models.absentVoiceNote} ${tr.voiceHome.ownHereOnly}`}</Note>
                ) : !m.view ? (
                    m.loadError ? <Note tone="danger">{m.loadError}</Note> : <SkeletonRows rows={2} label={tr.models.readingCatalog} />
                ) : (
                    <>
                        <p class="k-set-voice-note">{ownCards.length ? tr.voiceLab.hasOwnAbout : byMode(tr.voiceLab.noOwnAboutSpeaker, tr.voiceLab.noOwnAboutVoice)}</p>
                        <OwnVoiceRows
                            cards={ownCards}
                            isAdmin={m.isAdmin}
                            notes={m.notes}
                            busy={m.busy}
                            onActivate={(cardId) => void m.activateTts(cardId, cardId)}
                            tightFor={m.tightFor}
                            onChanged={m.refreshView}
                            onRecord={() => setWizard(true)}
                            at={m.api}
                        />
                        {!m.isAdmin && <p class="k-set-voice-note">{tr.models.adminOnly}</p>}
                    </>
                )}
                {m.needs.dialog}
            </Sheet>
            {wizard && (
                <VoiceWizard
                    at={m.api}
                    onClose={() => {
                        setWizard(false);
                        m.refreshView();
                    }}
                />
            )}
        </>
    );
}

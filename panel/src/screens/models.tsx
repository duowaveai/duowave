// The models of hearing and voice of this computer (docs/plans/one-interface.md, stage 6; board `SetVoice`): which
// model recognizes speech and which voice answers, with their downloads, choices and restarts. One hook reads and acts
// (`useModels`), and the kit lays it out: the windows «Модели слуха», «Голос ответа» and «Свой голос» of «Голос и
// слух», and `ModelsScreen` for the Turbo's own page, which keeps its frame until it is drawn (answer 2 of the plan).

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, AsrCard, CharactersView, DownloadState, HomeVoice, ModelsView, SpeechVoice, TtsCard, TtsPending, VariantChipView, VariantsView, VoiceNeeds, api, can, isTight, needsOf, ownApi, problemOf, talkSpeech } from '../api';
import { useAudio } from '../audio';
import { tr } from '../i18n';
import { KComputer, KPause, KPlay, KUser } from '../kit/icons';
import { Button, Chip, ChipButton, Chips, IconButton, Note, Progress, Row, RowGroup, SearchField, Segments, Select, SkeletonRows, Tile } from '../kit/parts';
import type { CardNote } from '../ui/cards';
import { ask } from '../ui/confirm';
import { needsWhat, useNeedsFlow } from '../ui/needs';
import { MoreMenu, Sheet, WinSection } from '../ui/sheet';
import { onComputer } from '../voice-input';
import { byMode } from '../words';
import { usePanel } from '../shell/context';
import { useHomeDevices } from '../home-devices';
import { CloudSpeechCard } from './cloud-speech';
import { languageName, localAsrLine, localAsrPercent } from './local-asr';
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
function NoteLines({ note }: { note?: CardNote | null }) {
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
 * The models of this computer: read every 1.5 seconds while something shows them (`every` sets it), with what each
 * card says of itself and every action of the former screen: choose a voice or a hearing model, download, cancel,
 * delete, restart a server, «нужна модель», «памяти впритык — всё равно». A gateway without own models (the station's
 * build answers 501) is `absent`.
 */
/**
 * `own` — this computer's models, at its own gateway past the pass (the window «Этот компьютер» on a second computer).
 */
export function useModels({ every = 1500, own = false }: { every?: number; own?: boolean } = {}) {
    const src = own ? ownApi : api;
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
        let alive = true;
        let inFlight = false;
        let id: ReturnType<typeof setInterval> | undefined;
        const refresh = () => {
            if (inFlight) return;
            inFlight = true;
            src.models()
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
        id = setInterval(refresh, every);
        return () => {
            alive = false;
            clearInterval(id);
        };
    }, [every, panel.version]);

    const say = (id: string, note: CardNote) => setNotes((all) => ({ ...all, [id]: note }));
    const mark = (id: string, on: boolean) => setBusy((all) => ({ ...all, [id]: on }));
    const refreshView = () => void src.models().then(setView).catch(() => undefined);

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
            retry: ({ install, anyway }) => src.activateTts(modelId, voiceId, anyway, install),
        });
    };

    /** The mode «Свой» is without Yandex: going back to its voice or hearing is explained first, the second press goes. */
    const guardOwn = (what: 'voice' | 'recognition', id: string, confirm: () => void): void => {
        if (view?.mode !== 'own' || notes[id]?.notice) return confirm();
        say(id, { notice: what === 'voice' ? tr.models.guardVoice : tr.models.guardRecognition });
    };

    const activateTts = async (id: string, modelId: string, voiceId?: string) => {
        if (!isAdmin) return;
        // The gateway already said what the voice lacks: the window at once, without another request.
        const known = view?.tts.find((entry) => entry.id === id);
        if (known?.state === 'needs' && known.needs) return askModel(id, modelId, voiceId, known.needs);
        // An own voice raises the server of its model first: up to a minute.
        say(id, modelId.startsWith('own:') ? { notice: tr.models.loadingVoiceModel } : {});
        mark(id, true);
        try {
            const { needsRestart, pending } = await src.activateTts(modelId, voiceId, tightFor === id);
            setTightFor(null);
            if (pending) say(id, { notice: tr.models.voiceWillEnable });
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
            setView(await src.models());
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
                say(id, { notice: needsRestart ? tr.models.rememberedRestart : tr.models.working });
            }
            setView(await src.models());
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
            setView(await src.models());
        } catch (e) {
            say(id, { error: problemOf(e) });
        }
    };

    /** Stop a download: the half of the file goes with it. */
    const cancel = async (id: string) => {
        try {
            await src.cancelVoice(id);
            setView(await src.models());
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
            const next = await src.models();
            // A server that reads its voices itself forgot this one already; an old one forgets after a restart.
            const still = next.tts.find((card) => card.id === id)?.loaded;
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
            setView(await src.models());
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

    return {
        view,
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
 * once more. «Отменить» forgets the pending choice (DELETE /api/v1/models/tts/pending).
 */
function PendingVoice({ m, pending, title }: { m: Models; pending: TtsPending; title: string }) {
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
    return (
        <WinSection title={t.pendingTitle} aside={t.quoted(title)}>
            <Note tone={pending.state === 'tight' || pending.state === 'failed' ? 'warn' : undefined}>
                {pending.state === 'tight'
                    ? t.pendingTight(title, pending.reason ?? '')
                    : pending.state === 'failed'
                      ? t.pendingFailed(kind === 'file' ? t.verbDownload : kind === 'imprint' ? t.verbImprint : t.verbInstall, what, pending.reason ?? '')
                      : kind === 'file'
                        ? t.pendingDownloading(what, title)
                        : t.pendingInstalling(what, title)}
            </Note>
            {pending.state !== 'tight' && pending.state !== 'failed' && pending.progress !== undefined && <Progress value={pending.progress} label={t.installProgress(title)} />}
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
                        <Button kind="dark" busy={busy === 'anyway'} disabled={!!busy} onClick={() => void run('anyway', () => m.api.activateTts(pending.modelId, voiceId, true))}>
                            {t.enableAnyway}
                        </Button>
                    )}
                    {pending.state === 'failed' && (
                        <Button kind="dark" busy={busy === 'retry'} disabled={!!busy} onClick={() => void run('retry', () => m.api.activateTts(pending.modelId, voiceId, false, true))}>
                            {t.tryAgain}
                        </Button>
                    )}
                    <Button busy={busy === 'cancel'} disabled={!!busy} onClick={() => void run('cancel', () => m.cancelPending(title))}>
                        {t.cancelUpper}
                    </Button>
                </div>
            )}
        </WinSection>
    );
}

/**
 * «Чей голос отвечает» on the speaker, while a computer gives it its voice: the computer's voice (our answers in it,
 * Yandex's in Alice's) or Alice. The choice is the speaker's own; a move with the helper computer brings the computer's
 * choice. Without a helper computer the choice is there when a cloud voice is set up (docs/plans/speaker-alone.md). An
 * older gateway does not know the route: then there is no row.
 */
/** `titled: false` in a window whose title already asks «Чей голос отвечает» (owner 19.12): the row says only what
 * sounds now, framed as a group. */
/** The speaker's voice as the gateway says it, read again every 30 s and when `revision` changes. */
function useHomeVoice(revision: number): [HomeVoice | null, (state: HomeVoice) => void] {
    const [state, setState] = useState<HomeVoice | null>(null);
    useEffect(() => {
        let alive = true;
        const read = () =>
            api
                .homeVoice()
                .then((fresh) => alive && setState(fresh))
                .catch(() => {});
        void read();
        const id = setInterval(read, 30_000);
        return () => {
            alive = false;
            clearInterval(id);
        };
    }, [revision]);
    return [state, setState];
}

/**
 * In «Разговор и слух»: one row with what the speaker says in, leading to the speaker's window where it is chosen (owner
 * 19.12: the choice stays in one place). Without a speaker there is no Alice and no choice: no row.
 */
export function HomeVoiceRow({ name, onOpen }: { name: string; onOpen: () => void }) {
    const t = tr.models;
    const [state] = useHomeVoice(0);
    if (!state?.offered && !state?.cloud) return null;
    const value = state.chosen === 'alice' ? t.alice : state.chosen === 'cloud' ? t.cloudVoice : (state.voice ?? t.computerVoiceShort);
    return (
        <Row
            icon={
                <Tile>
                    <KSound size={16} />
                </Tile>
            }
            title={name}
            sub={t.whoseVoice}
            value={value}
            onClick={onOpen}
        />
    );
}

export function HomeVoiceChoice({ revision = 0, titled = true }: { revision?: number; titled?: boolean }) {
    const t = tr.models;
    const [state, setState] = useHomeVoice(revision);
    const [busy, setBusy] = useState<HomeVoice['chosen'] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const isAdmin = can('models.manage');

    if (!state?.offered && !state?.cloud) return null;
    const pick = async (voice: HomeVoice['chosen']) => {
        if (busy || voice === state.chosen) return;
        setBusy(voice);
        setError(null);
        try {
            setState(await api.setHomeVoice(voice));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const said =
        state.chosen === 'cloud'
            ? state.provider === 'own'
                ? t.allByCloud
                : t.ourByCloud
            : state.chosen === 'computer'
              ? !state.up
                  ? state.reached
                      ? t.computerNoVoiceHere
                      : t.computerDown
                  : state.provider === 'own'
                    ? t.allByComputer(state.voice)
                    : t.ourByComputer(state.voice)
              : t.aliceAnswers;
    const ours: HomeVoice['chosen'] = state.offered ? 'computer' : 'cloud';
    return (
        <div class={titled ? undefined : 'k-group'}>
            <div class="k-row k-set-voice-wrap is-seg">
                <Tile>
                    <KSound size={16} />
                </Tile>
                <span class="k-row-main">
                    {titled ? (
                        <>
                            <span class="k-row-t">{t.whoseVoice}</span>
                            <span class="k-row-s">{said}</span>
                        </>
                    ) : (
                        <span class="k-row-t is-plain">{said}</span>
                    )}
                </span>
                <span class="k-row-end">
                    <Segments<HomeVoice['chosen']>
                        role="group"
                        size="sm"
                        label={t.whoseVoice}
                        value={state.chosen}
                        onChange={(next) => void pick(next)}
                        items={[
                            { id: ours, label: state.offered ? t.computerVoiceShort : t.cloudVoice, disabled: !isAdmin || !!busy },
                            { id: 'alice', label: t.alice, disabled: !isAdmin || !!busy },
                        ]}
                    />
                </span>
            </div>
            {error && (
                <div class="k-set-voice-under">
                    <p class="k-set-voice-note is-error" role="alert">
                        {error}
                    </p>
                </div>
            )}
        </div>
    );
}

/**
 * The gateway on the speaker itself has no own models and no voice lab: hearing and voice go through a cloud (set here,
 * CloudSpeechCard); the own voices live on a computer-Turbo, and the button leads to its page.
 */
function LocalModelsAbsent({ kind, page = false }: { kind: ModelsTab; page?: boolean }) {
    const t = tr.models;
    const [revision, setRevision] = useState(0);
    const panel = usePanel();
    const devices = useHomeDevices();
    // A Turbo's voices and hearing are chosen on its page «Этот компьютер» (the 18.11 check, item 28).
    const turbo = devices.view?.devices.find((device) => device.kind === 'computer' && device.roles.includes('turbo'));
    const openComputer = (): void => (turbo ? panel.go('settings', 'devices', turbo.id, { view: 'computer' }) : panel.go('settings', 'devices'));
    return (
        <>
            {kind === 'voice' && !page && (
                <RowGroup>
                    <HomeVoiceChoice revision={revision} />
                </RowGroup>
            )}
            <CloudSpeechCard part={kind === 'voice' ? 'voice' : 'hearing'} onChanged={() => setRevision((n) => n + 1)} />
            <WinSection title={kind === 'voice' ? t.ownVoicesHere : t.ownRecognitionHere}>
                <p class="k-set-voice-note">
                    {kind === 'voice' ? t.absentVoiceNote : t.absentAsrNote}
                    {page && kind === 'voice' ? ` ${tr.voiceHome.ownHereOnly}` : ''}
                </p>
                {!page && (
                    <div class="k-chips">
                        <Button icon={<KComputer size={16} />} onClick={openComputer}>
                            {kind === 'voice' ? t.openComputerVoices : t.openComputerHearing}
                        </Button>
                    </div>
                )}
            </WinSection>
        </>
    );
}

/** The models of hearing: what works now (or waits for a restart), the advised ones for the home's language, the rest. */
export function HearingList({ m }: { m: Models }) {
    const t = tr.models;
    const [browse, setBrowse] = useState(false);
    // The Turbo's panel (a computer that only helps): the speaker's mode is not about its hearing.
    const turboPanel = usePanel().role.role === 'helper';
    const view = m.view;
    if (m.absent) return <LocalModelsAbsent kind="recognition" page />;
    if (!view) return m.loadError ? <Note tone="danger">{m.loadError}</Note> : <SkeletonRows rows={3} label={t.readingCatalog} />;
    const local = view.localAsr;
    // GigaAM v4 is advised (on a computer its RNNT; v3 CTC stays, v4 CTC has no GGUF). A gateway without the mark: at least the badge.
    const advised = (card: AsrCard): boolean => card.recommended ?? card.badge === 'рекомендуем';
    // The mode «Микрофон»: Yandex's hearing is the speaker with Yandex, it is not here (an older base could keep it).
    const asrCards = onComputer() ? view.asr.filter((card) => card.id !== 'yandex') : view.asr;
    const currentAsr = asrCards.filter((card) => card.active || card.pending);
    const advisedAsr = asrCards.filter((card) => advised(card) && !currentAsr.includes(card));
    const otherAsr = asrCards.filter((card) => !advised(card) && !currentAsr.includes(card));
    // A hearing model by its name (as the gateway calls them): the card's title, else the name itself.
    const asrTitle = (model: string | null | undefined): string => view.asr.find((card) => card.model === model)?.title ?? model ?? '';
    // The model the home's language asks for: none here knows it.
    const neededAsr = local?.needs ? view.asr.find((card) => card.model === local.needs) : undefined;
    const status = view.mode === 'relay' && !turboPanel ? t.hearingRelay : local ? localAsrLine(local) : view.asrLoaded ? t.hearingWorking(view.asrLoaded) : t.serverSilent;

    /** One hearing model: works, waits for a restart, or «Включить». On this computer the chosen model downloads (its
     * size is on the row) and stands up by itself; models without a GGUF file run only on a server. */
    const asrRow = (card: AsrCard) => {
        const note = m.notes[card.id];
        const meta = card.local?.runsHere && !card.local.installed ? [card.license, t.downloadsSize(Math.round(card.local.size / 1_000_000))].filter(Boolean).join(' · ') : card.license;
        const end = card.active ? (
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
                    sub={subLine(card.description, meta)}
                    value={card.badge ? <Chip>{card.badge}</Chip> : undefined}
                    end={end}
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
            <WinSection title={t.hearingTitle} aside={status}>
                {local?.phase === 'downloading' && <Progress value={localAsrPercent(local)} label={t.recognitionModel} />}
                {local && (local.phase === 'failed' || local.gpuFailed) && (
                    <Note tone={local.phase === 'failed' ? 'danger' : 'warn'}>
                        {local.phase === 'failed' ? (local.error ?? t.recognitionNotStarted) : t.gpuFailedCpu}
                    </Note>
                )}
                {local && (local.phase === 'failed' || local.gpuFailed) && m.isAdmin && (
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
function VoiceRow({ m, card }: { m: Models; card: TtsCard }) {
    const t = tr.models;
    const view = m.view!;
    const download = view.downloads.find((entry) => entry.id === card.id);
    const note = m.notes[card.id];
    const downloading = download?.state === 'downloading';
    // A download is shown once: the bar under the row with its share and «Отмена» at the right, no chip and no
    // second share on the button.
    const value = card.active ? <Chip tone="ok">{card.engine === 'yandex' ? t.pillAliceVoice : t.speakingNow}</Chip> : downloading ? null : <VoiceStateChip voice={card} />;
    // Size and license: a person should see what they take (Piper's voices differ in both).
    const meta = [card.size, card.license].filter(Boolean).join(' · ');
    let end: preact.ComponentChildren = null;
    if (card.state === 'unsupported' && !card.active) end = null;
    else if (card.engine === 'yandex') {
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
    } else if (!card.loaded) {
        // The file is here, but the server has not loaded it yet (downloaded after it started): without a restart it
        // would be silent or not it.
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
    return (
        <div>
            <Row
                icon={
                    <Tile>
                        <KSound size={16} />
                    </Tile>
                }
                title={card.title}
                sub={subLine(card.description, meta)}
                value={value}
                end={end || undefined}
            />
            {(several || (download && download.state !== 'done') || installing || reason || hasNote(note)) && (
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
export function VoicesList({ m, page = false, onOwn }: { m: Models; page?: boolean; onOwn?: () => void }) {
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

    if (m.absent) return <LocalModelsAbsent kind="voice" page={page} />;
    const view = m.view;
    if (!view) return m.loadError ? <Note tone="danger">{m.loadError}</Note> : <SkeletonRows rows={4} label={t.readingCatalog} />;

    const needle = filter.trim().toLowerCase();
    // The voices under the filters: language and quality from the selects, the text by name, description and language.
    const voiceMatches = (card: TtsCard): boolean => {
        const code = langOf(card.locale);
        if (language && code !== language) return false;
        if (quality && card.quality !== quality) return false;
        if (!needle) return true;
        return `${card.title} ${card.description} ${card.voice ?? ''} ${LANGUAGES[code] ?? ''}`.toLowerCase().includes(needle);
    };
    const yandexCard = onComputer() ? undefined : view.tts.find((card) => card.engine === 'yandex');
    const ownCards = view.tts.filter((card) => card.group === 'own');
    // The characters' voices are voices too, and can be chosen (finding 11 of the 19.11 test). The gateway sends them
    // with the group «character».
    const characterCards = view.tts.filter((card) => card.group === 'character');
    const recommendedCards = view.tts.filter((card) => card.source === 'builtin');
    const downloadedCards = view.tts.filter((card) => card.source === 'registry' && card.installed);
    const registryRest = view.tts.filter((card) => card.source === 'registry' && !card.installed);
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
            {page && characterVoices}
            {page && ownVoices}
            {pending && !page && <PendingVoice m={m} pending={pending} title={pendingTitle} />}
            {!pending && !page && m.canceled && <Note>{m.canceled.stopped ? t.canceledStopped(m.canceled.title) : t.canceled(m.canceled.title)}</Note>}
            {view.ttsManaged && ['installing', 'starting', 'failed'].includes(view.ttsManaged.phase) && (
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
            {(yandexCard || view.mode === 'relay') && (
                <WinSection title={byMode(t.voiceAriaSpeaker, t.voiceAriaComputer)} aside={view.mode === 'relay' ? t.voiceRelay : undefined}>
                    {yandexCard && (
                        <RowGroup>
                            <VoiceRow m={m} card={yandexCard} />
                        </RowGroup>
                    )}
                    {view.mode === 'relay' && <Note>{t.relayNote}</Note>}
                </WinSection>
            )}
            {!page && characterVoices}
            {!page && ownVoices}
            <WinSection title={t.readyVoices} aside={t.readyVoicesAbout}>
                <p class="k-set-voice-note">{view.speaking === 'own' && !view.ttsUp ? t.voiceServerSilent : t.readyVoicesNote}</p>
                <RowGroup>
                    {[...recommendedCards, ...downloadedCards].map((card) => (
                        <VoiceRow key={card.id} m={m} card={card} />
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
                                        <VoiceRow key={card.id} m={m} card={card} />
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
    return (
        <WinSection
            title={tr.voiceLab.ownVoice}
            aside={
                m.isAdmin && (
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
                at={m.api}
            />
        </WinSection>
    );
}

/**
 * The models of the computer for the Turbo's own page (helper-pc.tsx), which keeps its frame until it is drawn (answer 2):
 * hearing and voice, with segments on top unless `bare`. `page` — the frame of «Голос и слух» in the station's window.
 */
export function ModelsScreen({ tab, onTab, bare = false, page = false }: { tab: ModelsTab; onTab: (tab: ModelsTab) => void; bare?: boolean; page?: boolean }) {
    const t = tr.models;
    const m = useModels();
    return (
        <div class="k-page">
            {!bare && (
                <Segments<ModelsTab>
                    label={t.tabsLabel}
                    value={tab}
                    onChange={onTab}
                    items={[
                        { id: 'voice', label: t.tabVoice },
                        { id: 'recognition', label: t.tabHearing },
                    ]}
                />
            )}
            {tab === 'recognition' ? <HearingList m={m} /> : <VoicesList m={m} page={page} />}
        </div>
    );
}

/** The window «Модели слуха» of «Голос и слух»: every model of hearing this computer can run, and the cloud's. */
export function HearingModelsWindow({ onClose, own = false }: { onClose: () => void; own?: boolean }) {
    const m = useModels({ own });
    return (
        <Sheet title={tr.models.hearingWindow} about={tr.models.hearingWindowAbout} icon={<KPackage size={20} />} onClose={onClose}>
            <HearingList m={m} />
            {m.needs.dialog}
        </Sheet>
    );
}

/** «Послушать» at a voice that is not chosen yet: a phrase said in that voice (`/api/v1/talk/speech` with a voice). */
export function VoicePlay({ label, voice }: { label: string; voice: SpeechVoice }) {
    const audio = useAudio();
    const id = `voice:${'cloud' in voice ? voice.cloud : `${voice.modelId}:${voice.voiceId ?? ''}`}`;
    const playing = audio.playing === id;
    return (
        <IconButton
            kind="plain"
            size={16}
            icon={playing ? KPause : KPlay}
            label={playing ? tr.voiceLab.stop : tr.voiceLab.listenTo(label)}
            aria-pressed={playing}
            onClick={() => void audio.toggle(id, () => talkSpeech(tr.setVoice.samplePhrase, undefined, voice)).catch(() => undefined)}
        />
    );
}

/**
 * The voices of the home's language (the variants' chips, docs/plans/onboarding-computer.md, part F): one press installs
 * the voice with its download and turns it on; a cloud voice gives way to the one chosen here.
 */
function LanguageVoices({ view, onChanged }: { view: VariantsView; onChanged: () => void }) {
    const t = tr.models;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const pick = async (chip: VariantChipView) => {
        setBusy(chip.voiceId);
        setProblem(null);
        try {
            if (view.voice.side === 'cloud') await api.setVariant({ voice: 'here' });
            await api.activateTts(chip.modelId, chip.voiceId, false, true);
            onChanged();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    return (
        <WinSection title={t.languageVoices} aside={t.languageVoicesAbout}>
            <Chips label={t.languageVoices}>
                {view.voices.map((chip) => (
                    <span key={chip.voiceId} class="k-set-voice-pair">
                        <ChipButton selected={chip.active && view.voice.side === 'here'} disabled={!!busy || !can('models.manage')} onClick={() => void pick(chip)}>
                            {busy === chip.voiceId && <span class="k-spinner" aria-hidden="true" />}
                            {chip.title}
                        </ChipButton>
                        {/* «Послушать» before choosing (stage 10, item 4): the gateway says a phrase in this voice. */}
                        {chip.installed && <VoicePlay label={chip.title} voice={{ modelId: chip.modelId, voiceId: chip.voiceId }} />}
                    </span>
                ))}
            </Chips>
            {problem && (
                <p class="k-set-voice-note is-error" role="alert">
                    {problem}
                </p>
            )}
        </WinSection>
    );
}

/**
 * The window «Голос ответа»: every voice that can answer; the own ones open their window, which takes this one's place.
 * `quick` — the variants of a computer: the voices of the home's language stand on top, one press each.
 */
export function VoicesWindow({ onClose, quick, own = false }: { onClose: () => void; quick?: { view: VariantsView; onChanged: () => void }; own?: boolean }) {
    const m = useModels({ own });
    const [ownVoice, setOwnVoice] = useState(false);
    return (
        <>
            <Sheet title={tr.models.voicesWindow} about={tr.models.voicesWindowAbout} icon={<KSound size={20} />} onClose={onClose}>
                {quick && quick.view.voices.length > 0 && (
                    <LanguageVoices
                        view={quick.view}
                        onChanged={() => {
                            quick.onChanged();
                            m.refreshView();
                        }}
                    />
                )}
                <VoicesList m={m} page onOwn={() => setOwnVoice(true)} />
            </Sheet>
            {ownVoice && <OwnVoiceWindow own={own} onClose={() => setOwnVoice(false)} />}
        </>
    );
}

/** The window «Свой голос»: the own voices taken here, choose and listen, and «Создать свой голос» opens the wizard. */
export function OwnVoiceWindow({ onClose, own = false }: { onClose: () => void; own?: boolean }) {
    const m = useModels({ own });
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

/** «Послушать» at the voice that answers: its sample when it has one (an own voice, a character's), else a phrase. */
export function listenOf(m: Models, phrase: () => Promise<Blob>): { id: string; load: () => Promise<Blob> } | null {
    const view = m.view;
    if (!view) return null;
    const card = view.tts.find((entry) => entry.active);
    if (card?.own && card.own.samples > 0) {
        const own = card.own;
        return { id: `sample:${card.id}`, load: () => m.api.sampleAudio(own.id, 1) };
    }
    const sample = card ? m.sampleOf(card.id) : null;
    if (sample) return { id: `media:${card!.id}`, load: () => m.api.media(sample) };
    // No sample: a phrase through `/api/v1/talk/speech`, which speaks in the voice that answers now; Alice's cannot.
    if (view.voice !== 'own' || !card || card.engine === 'yandex') return null;
    return { id: `phrase:${card.id}`, load: phrase };
}


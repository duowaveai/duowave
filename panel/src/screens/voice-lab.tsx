// «Свой голос»: a print of the owner's voice (zero-shot, no training): a wizard of three steps and the rows of the own
// voices. The model is installed by a button, takes are recorded by the microphone or added as a file. The gateway
// watches the memory: tight, it warns (one may go «anyway»), and a run that crowds the talk stops. There is no limit
// of its own. Choosing a voice is as for any voice: activateTts with the id `own:<voice>`. Laid out with the kit
// (docs/plans/one-interface.md, stage 6): the rows stand in the window «Свой голос» of «Голос и слух» and in the
// character's window, the wizard is a window of its own.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, can, CloneEngineId, HomeVoice, isTight, needsOf, ownApi, problemOf, TtsCard, VoiceLabEngine, VoiceLabTake, VoiceLabView } from '../api';
import { useAudio } from '../audio';
import { formatNumber, tr } from '../i18n';
import { KBackIcon, KChevron, KMic, KPause, KPlay, KTrash, KUser } from '../kit/icons';
import { Button, Chip, Chips, Field, IconButton, Input, Note, Progress, Row, RowGroup, Select, Tile } from '../kit/parts';
import { fileToWav, MAX_TAKE_SECONDS, microphones, Recorder, recordingSupport } from '../recorder';
import type { CardNote } from '../ui/cards';
import { ask } from '../ui/confirm';
import { useNeedsFlow, voicePill } from '../ui/needs';
import { MicProblem } from '../ui/permissions';
import { MoreMenu, Sheet, SkeletonRows, WinSection } from '../ui/sheet';
import { VIA, VIA_LINK } from '../via';
import { byMode } from '../words';
import { RadioRows } from './voice-input';
import '../kit/areas/set-voice.css';

const fixed1 = (value: number): string => formatNumber(value, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const gb = (mb: number): string => fixed1(mb / 1024);
const clock = (seconds: number): string => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;

const devices = (): Record<string, string> => ({
    mps: tr.voiceLab.deviceMps,
    cuda: tr.voiceLab.deviceCuda,
    cpu: tr.voiceLab.deviceCpu,
});

const verdicts = (): Record<VoiceLabTake['verdict'], { text: string; ok: boolean; hint?: string }> => ({
    good: { text: tr.voiceLab.verdictGood, ok: true },
    short: { text: tr.voiceLab.verdictShort, ok: false, hint: tr.voiceLab.hintShort },
    quiet: { text: tr.voiceLab.verdictQuiet, ok: false, hint: tr.voiceLab.hintQuiet },
    noisy: { text: tr.voiceLab.verdictNoisy, ok: false, hint: tr.voiceLab.hintNoisy },
    clipped: { text: tr.voiceLab.verdictClipped, ok: false, hint: tr.voiceLab.hintClipped },
});

/** The gateway own voices are made, kept and chosen at: the home's (`api`), or this computer's past the pass (`ownApi`). */
type Gateway = typeof api;

/**
 * The window shows a speaker hub's home through the pass (a Turbo's main window, `?via=` without `link:`). A speaker has
 * no voice lab (its build answers 501, crates/duowave-voice/src/voice_lab/mod.rs): the voice is made at this computer,
 * and the speaker speaks it while it takes this computer's voice (helpers/home_voice.rs, «Голос компьютера»). The
 * owner's own voice on top of the character's stays when the hub names the same character again (home_server/serve.rs).
 */
export const speakerHub = (): boolean => !!VIA && !VIA_LINK;

/** A note of a voice under its row: a hint, a warning one may pass, or the last press's error. */
function Said({ note }: { note?: CardNote | null }) {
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

/** The voice's state as a chip: needs a model, downloads, will not go here. A ready voice needs none. */
export function VoiceStateChip({ voice }: { voice: Parameters<typeof voicePill>[0] }) {
    const pill = voicePill(voice);
    if (!pill) return null;
    return <Chip tone={pill.cls === 'pill-yandex' ? 'warn' : 'outline'}>{pill.text}</Chip>;
}

/**
 * Play a voice's sample, or stop it: one sound at a time in the whole panel. `marked`: with ▶ before the word.
 * `onProblem`: why it did not sound; null at the next press.
 */
export function ListenButton({ id, load, label, size, marked, onProblem }: { id: string; load: () => Promise<Blob>; label: string; size?: 'sm'; marked?: boolean; onProblem?: (text: string | null) => void }) {
    const audio = useAudio();
    const playing = audio.playing === id;
    const press = () => {
        onProblem?.(null);
        void audio.toggle(id, load).catch((error) => {
            const problem = problemOf(error);
            onProblem?.(problem);
        });
    };
    return (
        <Button size={size} icon={marked && !playing ? <KPlay size={14} /> : undefined} aria-pressed={playing} aria-label={playing ? tr.voiceLab.stop : tr.voiceLab.listenTo(label)} onClick={press}>
            {playing ? tr.voiceLab.stop : tr.voiceLab.play}
        </Button>
    );
}

/**
 * The own voices as rows of one group: listen, choose, rename, delete, take again for another model. In the window
 * «Свой голос» and in the character's window («Собрать своего»). `fixed` — the characters' voices: they come and go
 * with the character, nothing to rename or delete here.
 */
export function OwnVoiceRows({
    cards,
    isAdmin,
    notes,
    busy,
    onActivate,
    tightFor,
    onChanged,
    fixed = false,
    onRecord,
    sampleOf,
    at = api,
}: {
    cards: TtsCard[];
    isAdmin: boolean;
    notes: Record<string, CardNote>;
    busy: Record<string, boolean>;
    onActivate: (cardId: string) => void;
    /** A voice the gateway answered «памяти впритык» for: its button is «включить всё равно». */
    tightFor?: string | null;
    onChanged: () => void;
    /** The characters' voices: installed and removed with the character, never renamed or deleted here. */
    fixed?: boolean;
    /** «Записать заново»: open the wizard of the own voice. */
    onRecord?: () => void;
    /** A voice that is not an own one but has a sample (a character's greeting): how to load it for «Послушать». */
    sampleOf?: (card: TtsCard) => (() => Promise<Blob>) | null;
    /** The gateway the cards come from (`Models.api`): renamed, taken again, deleted and listened to there. */
    at?: Gateway;
}) {
    const t = tr.voiceLab;
    const [renaming, setRenaming] = useState<{ id: string; name: string } | null>(null);
    const [problems, setProblems] = useState<Record<string, string>>({});
    /** «Переснять для <модель> из ваших записей» (finding 11 of the 19.11 test): a new voice beside it, from the same takes. */
    const [retaking, setRetaking] = useState<string | null>(null);
    const [retaken, setRetaken] = useState<Record<string, string>>({});

    const rename = async (card: TtsCard) => {
        if (!renaming || !card.own) return;
        try {
            await at.renameVoice(card.own.id, renaming.name);
            setRenaming(null);
            onChanged();
        } catch (error) {
            setProblems((all) => ({ ...all, [card.id]: problemOf(error) }));
        }
    };
    const retake = async (card: TtsCard, engine: string) => {
        if (!card.own) return;
        setRetaking(`${card.id}:${engine}`);
        try {
            await at.reimprintVoice(card.own.id, engine);
            setRetaken((all) => ({ ...all, [card.id]: tr.ui.reimprinting }));
            onChanged();
        } catch (error) {
            setProblems((all) => ({ ...all, [card.id]: problemOf(error) }));
        } finally {
            setRetaking(null);
        }
    };
    const remove = async (card: TtsCard) => {
        if (!card.own) return;
        const yes = await ask({ title: t.removeTitle(card.title), text: t.removeText, ok: t.removeOk, danger: true });
        if (!yes) return;
        try {
            await at.deleteVoice(card.own.id);
            onChanged();
        } catch (error) {
            setProblems((all) => ({ ...all, [card.id]: problemOf(error) }));
        }
    };

    if (cards.length === 0) return null;
    return (
        <RowGroup>
            {cards.map((card) => {
                const own = card.own;
                const editing = !!renaming && !!own && renaming.id === own.id;
                const retakes = isAdmin && own && !fixed && (own.retake?.length || own.retakeNone);
                const sub = [card.description?.replace(/\.\s*$/, ''), own?.refSeconds ? t.sampleSeconds(fixed1(own.refSeconds)) : null].filter(Boolean).join(' · ');
                const note = problems[card.id] ? { error: problems[card.id] } : notes[card.id];
                const sample = sampleOf?.(card) ?? null;
                // One character comes on several models: which one to take, and what each is like.
                const advice = fixed && !!(own?.about || own?.recommended || own?.bestQuality);
                const under =
                    advice ||
                    !!voicePill(card) ||
                    (card.state === 'installing' && card.progress !== undefined) ||
                    (!!card.reason && card.state !== 'ready') ||
                    !!retakes ||
                    !!retaken[card.id] ||
                    !!(note?.notice || note?.warning || note?.error) ||
                    editing;
                return (
                    <div key={card.id}>
                        <Row
                            icon={
                                <Tile>
                                    <KUser size={16} />
                                </Tile>
                            }
                            title={card.title}
                            sub={sub || undefined}
                            value={card.active ? <Chip tone="ok">{t.speaksNow}</Chip> : undefined}
                            end={
                                <>
                                    {own && own.samples > 0 && <ListenButton size="sm" id={`sample:${card.id}`} label={card.title} load={() => at.sampleAudio(own.id, 1)} />}
                                    {!own && sample && <ListenButton size="sm" id={`media:${card.id}`} label={card.title} load={sample} />}
                                    {!card.active && isAdmin && card.state !== 'unsupported' && (
                                        <Button size="sm" busy={busy[card.id]} onClick={() => onActivate(card.id)}>
                                            {tightFor === card.id ? t.activateAnyway : t.choose}
                                        </Button>
                                    )}
                                    {isAdmin && own && !fixed && (
                                        <MoreMenu
                                            title={card.title}
                                            items={[
                                                { label: t.rename, act: () => setRenaming({ id: own.id, name: card.title }) },
                                                ...(card.active ? [] : [{ label: t.remove, act: () => void remove(card), danger: true }]),
                                            ]}
                                        />
                                    )}
                                </>
                            }
                        />
                        {under && (
                        <div class="k-set-voice-under">
                            <Chips>
                                {fixed && own?.recommended && <Chip tone="ok">{t.recommended}</Chip>}
                                {fixed && own?.bestQuality && <Chip tone="outline">{t.bestQuality}</Chip>}
                                <VoiceStateChip voice={card} />
                            </Chips>
                            {fixed && own?.about && <p class="k-set-voice-note">{own.about}</p>}
                            {card.state === 'installing' && card.progress !== undefined && <Progress value={card.progress} label={t.installing(card.title)} />}
                            {card.reason && card.state !== 'ready' && <p class="k-set-voice-note">{card.reason}</p>}
                            {retakes && (
                                <Chips>
                                    {(own.retake ?? []).map((other) => (
                                        <Button key={other.engine} size="sm" busy={retaking === `${card.id}:${other.engine}`} onClick={() => void retake(card, other.engine)}>
                                            {t.retakeFor(other.title)}
                                        </Button>
                                    ))}
                                    {own.retakeNone && onRecord && (
                                        <Button size="sm" onClick={onRecord}>
                                            {t.recordAgain}
                                        </Button>
                                    )}
                                </Chips>
                            )}
                            {retakes && own.retakeNone && <p class="k-set-voice-note">{own.retakeNone}</p>}
                            {retaken[card.id] && <p class="k-set-voice-note">{retaken[card.id]}</p>}
                            <Said note={note} />
                            {editing && (
                                <div class="k-set-voice-filters">
                                    <Input
                                        aria-label={t.voiceNameLabel}
                                        maxLength={60}
                                        value={renaming!.name}
                                        onInput={(event) => setRenaming({ id: own!.id, name: (event.target as HTMLInputElement).value })}
                                        onKeyDown={(event) => {
                                            if (event.key === 'Enter') void rename(card);
                                            if (event.key === 'Escape') {
                                                // Esc drops the name, not the window around it.
                                                event.preventDefault();
                                                setRenaming(null);
                                            }
                                        }}
                                    />
                                    <Button kind="dark" onClick={() => void rename(card)}>
                                        {t.save}
                                    </Button>
                                    <Button onClick={() => setRenaming(null)}>{t.cancel}</Button>
                                </div>
                            )}
                        </div>
                        )}
                    </div>
                );
            })}
        </RowGroup>
    );
}

type Step = 1 | 2 | 3;

/**
 * The wizard «Свой голос» is open, and its step is kept by the tab: when the page around it is drawn again (the frame of
 * the computer's page, a section read again), the wizard opens again on the same step instead of vanishing midway (the
 * 18.11 check, item 36: after «Дальше» the window was gone and the voice never started). Takes and the engine live on
 * the computer: they are whole anyway.
 */
const WIZARD_KEY = 'voice-wizard-step';

export function voiceWizardOpen(): boolean {
    try {
        return sessionStorage.getItem(WIZARD_KEY) !== null;
    } catch {
        return false;
    }
}

function rememberStep(step: Step | null): void {
    try {
        if (step === null) sessionStorage.removeItem(WIZARD_KEY);
        else sessionStorage.setItem(WIZARD_KEY, String(step));
    } catch {
        // a private window: the wizard lives while it is open
    }
}

function rememberedStep(): Step {
    try {
        const step = Number(sessionStorage.getItem(WIZARD_KEY));
        return step === 2 || step === 3 ? step : 1;
    } catch {
        return 1;
    }
}

/** The wizard «Свой голос»: the model, the takes, the print. */
export function VoiceWizard({ onClose: close, at }: { onClose: () => void; at?: Gateway }) {
    const t = tr.voiceLab;
    /** Where the voice is made: the window's own models' gateway, and always this computer's in a speaker hub's window. */
    const gate: Gateway = speakerHub() ? ownApi : (at ?? api);
    const [lab, setLab] = useState<VoiceLabView | null>(null);
    const [loadError, setLoadError] = useState<string | null>(null);
    const [step, setStepNow] = useState<Step>(rememberedStep);
    const setStep = (next: Step): void => {
        rememberStep(next);
        setStepNow(next);
    };
    useEffect(() => rememberStep(step), []);
    const onClose = (): void => {
        rememberStep(null);
        close();
    };
    const [engine, setEngine] = useState<CloneEngineId | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [working, setWorking] = useState<string | null>(null);
    /** The main action of step 3 stands at the bottom of the window: take the print, turn the voice on, «Готово» (item 37). */
    const [primary, setPrimary] = useState<Primary | null>(null);

    const refresh = async () => {
        try {
            const fresh = await gate.voiceLab();
            setLab(fresh);
            setLoadError(null);
            return fresh;
        } catch (error) {
            setLoadError(problemOf(error));
            return null;
        }
    };

    useEffect(() => {
        let alive = true;
        let inFlight = false;
        const tick = () => {
            if (inFlight) return;
            inFlight = true;
            void refresh().finally(() => (inFlight = false));
        };
        tick();
        const id = setInterval(() => alive && tick(), 1500);
        return () => {
            alive = false;
            clearInterval(id);
        };
    }, []);

    // The default model is one already here, else the recommended one, if it works here.
    useEffect(() => {
        if (!lab || engine) return;
        const fits = lab.engines.filter((entry) => entry.status !== 'unsupported');
        const here = fits.filter((entry) => entry.status === 'ready');
        const pick = (here.length ? here : fits).find((entry) => entry.recommended) ?? here[0] ?? fits[0];
        if (pick) setEngine(pick.id);
    }, [lab]);

    const act = async (what: string, run: () => Promise<unknown>) => {
        setProblem(null);
        setWorking(what);
        try {
            await run();
            await refresh();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setWorking(null);
        }
    };

    const chosen = lab?.engines.find((entry) => entry.id === engine);
    const job = lab?.job;
    const imprintRunning = job?.kind === 'imprint' && job.state === 'running';
    const titles: Record<Step, string> = { 1: t.stepModel, 2: t.stepRecord, 3: t.stepImprint };
    const step1Blocked = chosen?.status !== 'ready';
    const step2Blocked = !lab || lab.draft.seconds < 15;

    // The wizard is not closed by a tap outside or Esc (a recording may be on): «Закрыть» on the first step stays its way
    // out, «Готово» finishes; the step forward is the window's one main action.
    const footer = (
        <>
            {step === 1 ? (
                <Button onClick={onClose}>{t.close}</Button>
            ) : (
                <Button icon={<KBackIcon size={16} />} disabled={imprintRunning} onClick={() => setStep((step - 1) as Step)}>
                    {t.back}
                </Button>
            )}
            <span class="k-win-grow" />
            {step === 1 && (
                <Button kind="dark" disabled={step1Blocked} onClick={() => setStep(2)}>
                    {t.next}
                    <KChevron size={16} />
                </Button>
            )}
            {step === 2 && (
                <Button kind="dark" disabled={step2Blocked} onClick={() => setStep(3)}>
                    {t.next}
                    <KChevron size={16} />
                </Button>
            )}
            {step === 3 && primary && !primary.done && (
                <Button kind="dark" disabled={primary.disabled} busy={primary.busy} onClick={primary.run}>
                    {primary.label}
                </Button>
            )}
            {/* «Готово» only when the voice is taken and on (or the step has nothing to take: the lab is not here). */}
            {step === 3 && (primary ? primary.done : !lab?.available) && (
                <Button kind="dark" onClick={onClose}>
                    {t.done}
                </Button>
            )}
        </>
    );

    return (
        <Sheet
            title={t.ownVoice}
            meta={<Chip tone="outline">{t.stepAbout(step, titles[step])}</Chip>}
            icon={<KMic size={20} />}
            onClose={onClose}
            footer={footer}
            dismissable={false}
        >
            {!lab ? (
                loadError ? <Note tone="danger">{loadError}</Note> : <SkeletonRows rows={3} label={t.checkingComputer} />
            ) : !lab.available ? (
                <Note tone="danger">{lab.reason}</Note>
            ) : step === 1 ? (
                <EngineStep gate={gate} lab={lab} engine={engine} setEngine={setEngine} working={working} act={act} />
            ) : step === 2 ? (
                <RecordStep gate={gate} lab={lab} refresh={refresh} />
            ) : (
                <ImprintStep gate={gate} lab={lab} engine={engine!} working={working} act={act} setPrimary={setPrimary} />
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}

type Act = (what: string, run: () => Promise<unknown>) => Promise<void>;

/**
 * The main button at the bottom of step 3 (the 18.11 check, item 37: a green «Готово» closed the window while only a
 * button in the body took the print): while there is no voice, «Снять отпечаток» («Снять всё равно» when memory is
 * tight); while it is taken, its progress; taken, «Включить этот голос»; on, `done`, and then «Готово».
 */
interface Primary {
    label: string;
    run: () => void;
    busy?: boolean;
    disabled?: boolean;
    done?: boolean;
}

/** What a button waits for while another task runs: one heavy task at a time. */
function waitFor(lab: VoiceLabView, job: NonNullable<VoiceLabView['job']>): string {
    const title = lab.engines.find((entry) => entry.id === job.engine)?.title ?? job.engine;
    return job.kind === 'install' ? tr.voiceLab.waitInstall(title) : tr.voiceLab.waitImprint;
}

/** A task's progress: its stage and share, and the memory it takes. */
function JobLine({ label, percent, memoryMb }: { label: string; percent: number; memoryMb?: number }) {
    return (
        <>
            <Progress value={Math.max(3, percent)} label={label} />
            <p class="k-set-voice-note">
                {label} · {Math.round(percent)} %{memoryMb !== undefined ? tr.voiceLab.jobMemory(fixed1(memoryMb / 1024)) : ''}
            </p>
        </>
    );
}

function EngineStep({
    gate,
    lab,
    engine,
    setEngine,
    working,
    act,
}: {
    gate: Gateway;
    lab: VoiceLabView;
    engine: CloneEngineId | null;
    setEngine: (id: CloneEngineId) => void;
    working: string | null;
    act: Act;
}) {
    const t = tr.voiceLab;
    const job = lab.job;
    const status = (entry: VoiceLabEngine) => {
        if (entry.status === 'unsupported') return entry.reason;
        if (entry.status === 'ready') return t.engineReady(devices()[entry.device ?? 'cpu']);
        if (entry.status === 'installing') return undefined;
        return entry.device ? t.engineMissingDevice(entry.diskGb, devices()[entry.device]) : t.engineMissing(entry.diskGb);
    };
    return (
        <>
            {lab.platform?.summary && <p class="k-set-voice-note">{lab.platform.summary}.</p>}
            <WinSection
                title={t.engineGroupLabel}
                aside={
                    <Button size="sm" kind="ghost" onClick={() => void act('recheck', () => gate.voiceLabRecheck())}>
                        {t.recheck}
                    </Button>
                }
            >
                <RadioRows<CloneEngineId>
                    label={t.engineGroupLabel}
                    value={engine}
                    onPick={setEngine}
                    items={lab.engines.map((entry) => {
                        const installing = job?.kind === 'install' && job.engine === entry.id && job.state === 'running';
                        const failed = job?.kind === 'install' && job.engine === entry.id && job.state !== 'running' && job.state !== 'done';
                        const line = status(entry);
                        return {
                            id: entry.id,
                            title: entry.title,
                            sub: entry.about,
                            disabled: entry.status === 'unsupported',
                            under: (
                                <div class="k-set-voice-under is-inner">
                                    <Chips>
                                        {entry.recommended && <Chip tone="ok">{t.recommended}</Chip>}
                                        {entry.bestQuality && <Chip tone="outline">{t.bestQuality}</Chip>}
                                        {entry.license && <Chip tone="outline">{entry.license}</Chip>}
                                    </Chips>
                                    {line && <span class="k-set-voice-note">{line}</span>}
                                    {installing && job && <JobLine label={job.label} percent={job.percent} />}
                                    {installing && job?.log.length ? <code class="k-set-voice-log">{job.log[job.log.length - 1]}</code> : null}
                                    {failed && job?.error && <span class="k-set-voice-note is-error">{job.error}</span>}
                                    {entry.status === 'missing' && !installing && (
                                        <span class="k-chips">
                                            <Button
                                                size="sm"
                                                busy={working === `install:${entry.id}`}
                                                disabled={job?.state === 'running'}
                                                onClick={(event) => {
                                                    event.stopPropagation();
                                                    void act(`install:${entry.id}`, () => gate.installEngine(entry.id));
                                                }}
                                            >
                                                {working === `install:${entry.id}` ? t.starting : t.install}
                                            </Button>
                                            {job?.state === 'running' && <span class="k-set-voice-note">{waitFor(lab, job)}</span>}
                                        </span>
                                    )}
                                    {installing && (
                                        <span class="k-chips">
                                            <Button
                                                size="sm"
                                                onClick={(event) => {
                                                    event.stopPropagation();
                                                    void act('stop', () => gate.stopVoiceJob());
                                                }}
                                            >
                                                {t.stopJob}
                                            </Button>
                                        </span>
                                    )}
                                </div>
                            ),
                        };
                    })}
                />
            </WinSection>
            {!lab.platform?.uv && lab.engines.some((entry) => entry.status === 'missing') && <p class="k-set-voice-note">{t.needUv}</p>}
        </>
    );
}

function RecordStep({ gate, lab, refresh }: { gate: Gateway; lab: VoiceLabView; refresh: () => Promise<VoiceLabView | null> }) {
    const t = tr.voiceLab;
    const audio = useAudio();
    const support = recordingSupport();
    const [passage, setPassage] = useState(() => Math.min(lab.draft.takes.length, lab.passages.length - 1));
    const [recorder, setRecorder] = useState<Recorder | null>(null);
    const [level, setLevel] = useState(-90);
    const [seconds, setSeconds] = useState(0);
    const [uploading, setUploading] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [mics, setMics] = useState<Array<{ id: string; label: string }>>([]);
    const [mic, setMic] = useState<string>('');
    const recorderRef = useRef<Recorder | null>(null);
    const fileInput = useRef<HTMLInputElement>(null);

    useEffect(() => {
        if (support.ok) void microphones().then(setMics).catch(() => undefined);
        // The wizard closed in the middle of a take: the microphone is let go.
        return () => recorderRef.current?.cancel();
    }, []);

    const upload = async (wav: Blob) => {
        setUploading(true);
        try {
            await gate.addTake(wav, passage + 1);
            await refresh();
            setPassage((current) => Math.min(current + 1, lab.passages.length - 1));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setUploading(false);
        }
    };

    const stop = async () => {
        const current = recorderRef.current;
        if (!current) return;
        recorderRef.current = null;
        setRecorder(null);
        const { wav } = await current.stop();
        await upload(wav);
    };

    const start = async () => {
        setProblem(null);
        try {
            const started = await Recorder.start(mic || undefined, (db, elapsed) => {
                setLevel(db);
                setSeconds(elapsed);
                if (elapsed >= MAX_TAKE_SECONDS) void stop();
            });
            recorderRef.current = started;
            setRecorder(started);
            setSeconds(0);
            void microphones().then(setMics).catch(() => undefined); // with names now
        } catch (error) {
            setProblem((error as Error).message);
        }
    };

    const addFile = async (file: File | undefined) => {
        if (!file) return;
        setProblem(null);
        try {
            const { wav, seconds: length } = await fileToWav(file);
            if (length > 120) throw new Error(t.fileTooLong);
            await upload(wav);
        } catch (error) {
            setProblem(error instanceof Error && !('status' in error) ? error.message : problemOf(error));
        }
    };

    const loud = Math.max(0, Math.min(100, ((level + 60) / 60) * 100));
    const takes = lab.draft.takes;
    return (
        <>
            <WinSection title={t.howToRecord}>
                <Note>{t.howToRecordText}</Note>
            </WinSection>

            <WinSection
                title={t.passageOf(passage + 1, lab.passages.length)}
                aside={
                    <span class="k-chips">
                        <IconButton label={t.passageBack} icon={KBackIcon} size={16} disabled={passage === 0} onClick={() => setPassage((current) => Math.max(0, current - 1))} />
                        <IconButton
                            label={t.passageNext}
                            icon={KChevron}
                            size={16}
                            disabled={passage >= lab.passages.length - 1}
                            onClick={() => setPassage((current) => Math.min(lab.passages.length - 1, current + 1))}
                        />
                    </span>
                }
            >
                <p class="k-set-voice-passage">{lab.passages[passage]}</p>
            </WinSection>

            {support.ok ? (
                <>
                    {mics.length > 1 && !recorder && (
                        <Field label={t.micLabel}>
                            {(id) => (
                                <Select id={id} value={mic} onChange={(event) => setMic((event.target as HTMLSelectElement).value)}>
                                    <option value="">{t.micDefault}</option>
                                    {mics.map((entry) => (
                                        <option key={entry.id} value={entry.id}>
                                            {entry.label}
                                        </option>
                                    ))}
                                </Select>
                            )}
                        </Field>
                    )}
                    <div class="k-chips">
                        <Button kind={recorder ? 'danger' : 'plain'} busy={uploading} icon={<KMic size={16} />} onClick={() => void (recorder ? stop() : start())}>
                            {recorder ? t.stopRecording(clock(seconds)) : uploading ? t.saving : t.record}
                        </Button>
                        <input ref={fileInput} type="file" accept="audio/*" hidden onChange={(event) => void addFile((event.target as HTMLInputElement).files?.[0])} />
                        <Button busy={uploading} disabled={!!recorder} onClick={() => fileInput.current?.click()}>
                            {t.addFile}
                        </Button>
                    </div>
                    {recorder && (
                        <div class={`k-set-voice-meter${level > -6 ? ' is-loud' : ''}`} role="meter" aria-label={t.levelLabel} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(loud)}>
                            <span style={{ width: `${loud}%` }} />
                        </div>
                    )}
                    {recorder && seconds > 0 && seconds < 3 && <p class="k-set-voice-note">{t.speakMeter}</p>}
                </>
            ) : (
                <>
                    <Note>{support.reason}</Note>
                    <div class="k-chips">
                        <input ref={fileInput} type="file" accept="audio/*" hidden onChange={(event) => void addFile((event.target as HTMLInputElement).files?.[0])} />
                        <Button busy={uploading} onClick={() => fileInput.current?.click()}>
                            {t.addFile}
                        </Button>
                    </div>
                </>
            )}
            {problem && (
                <MicProblem>
                    <Note tone="danger">{problem}</Note>
                </MicProblem>
            )}

            {takes.length > 0 && (
                <WinSection title={t.takes(clock(lab.draft.seconds))} group>
                    {takes.map((take) => {
                        const verdict = verdicts()[take.verdict];
                        const key = `take:${take.n}`;
                        const playing = audio.playing === key;
                        return (
                            <Row
                                key={take.n}
                                title={t.take(take.n)}
                                sub={[`${clock(take.seconds)}${take.passage ? t.takePassage(take.passage) : ''}`, verdict.hint].filter(Boolean).join('. ')}
                                value={<Chip tone={verdict.ok ? 'ok' : 'warn'}>{verdict.text}</Chip>}
                                end={
                                    <>
                                        <IconButton label={playing ? t.stop : t.listenTo(t.take(take.n))} icon={playing ? KPause : KPlay} size={16} onClick={() => void audio.toggle(key, () => gate.takeAudio(take.n))} />
                                        <IconButton
                                            label={t.removeTake(take.n)}
                                            icon={KTrash}
                                            size={16}
                                            onClick={() =>
                                                void gate
                                                    .removeTake(take.n)
                                                    .then(refresh)
                                                    .catch((error) => setProblem(problemOf(error)))
                                            }
                                        />
                                    </>
                                }
                            />
                        );
                    })}
                </WinSection>
            )}
        </>
    );
}

function ImprintStep({
    gate,
    lab,
    engine,
    working,
    act,
    setPrimary,
}: {
    gate: Gateway;
    lab: VoiceLabView;
    engine: CloneEngineId;
    working: string | null;
    act: Act;
    setPrimary: (primary: Primary | null) => void;
}) {
    const t = tr.voiceLab;
    const audio = useAudio();
    const [name, setName] = useState(t.defaultName);
    const memory = lab.memory;
    const card = lab.engines.find((entry) => entry.id === engine);
    const title = card?.title ?? engine;
    const need = card?.needMb.imprint ?? 0;
    /** The gateway itself said «tight» (the panel could see the memory a little earlier): the next press is «anyway». */
    const [warned, setWarned] = useState<string | null>(null);
    const [enabling, setEnabling] = useState<'busy' | 'done' | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    /** The voice is tight on memory: the gateway's words; the next «Включить» goes anyway. */
    const [voiceTight, setVoiceTight] = useState<string | null>(null);
    /** «Снять ещё один»: the former print's result leaves the wizard. */
    const [putAside, setPutAside] = useState<string | null>(null);
    /** The voice turns on by itself once its model is in: what to say instead of «говорит вашим голосом». */
    const [pendingNote, setPendingNote] = useState<string | null>(null);
    /** The voice lacks a model (it was removed while the print was taken): the same «нужна модель», inside the wizard. */
    const needs = useNeedsFlow((message) => {
        setEnabling('done');
        setProblem(null);
        setPendingNote(message);
    }, gate);
    const job = lab.job?.kind === 'imprint' && lab.job.id !== putAside ? lab.job : undefined;
    const voiceId = job?.state === 'done' ? job.result?.voiceId : undefined;
    const voice = voiceId ? lab.voices.find((entry) => entry.id === voiceId) : undefined;
    // As the gateway decides: the computer is short of memory already, or the print is tight beside the talk's reserve.
    // It only warns: the owner decides to take it anyway.
    const short = memory.pressure !== 'normal';
    const tight = !!card && memory.poolMb - memory.reserveMb < need;
    const anyway = short || tight || warned !== null;
    const tightText = short
        ? t.tightShort
        : memory.poolMb >= need
          ? byMode(t.tightSpeaker, t.tightVoice)(gb(memory.poolMb), gb(need), gb(memory.reserveMb))
          : t.tightLow(gb(memory.poolMb), gb(need));

    const start = () =>
        act('imprint', async () => {
            try {
                await gate.imprint(engine, name.trim() || t.defaultName, anyway);
                setWarned(null);
            } catch (error) {
                if (!isTight(error)) throw error;
                setWarned(problemOf(error));
            }
        });

    const enable = async () => {
        if (!voice) return;
        setProblem(null);
        setEnabling('busy');
        try {
            await gate.activateTts(`own:${voice.id}`, undefined, voiceTight !== null);
            setVoiceTight(null);
            setPendingNote(null);
            setEnabling('done');
        } catch (error) {
            setEnabling(null);
            const wanted = needsOf(error);
            if (isTight(error)) setVoiceTight(problemOf(error));
            else if (wanted)
                needs.open({
                    who: voice.name,
                    needs: wanted,
                    ownId: voice.id,
                    retry: ({ install, anyway }) => gate.activateTts(`own:${voice.id}`, undefined, anyway, install),
                });
            else setProblem(problemOf(error));
        }
    };

    const running = job?.state === 'running';
    const otherRunning = !running && lab.job?.state === 'running';
    const primary: Primary = voice
        ? enabling === 'done'
            ? { label: t.done, run: () => undefined, done: true }
            : {
                  label: enabling === 'busy' ? t.loadingModel : voiceTight ? t.enableAnyway : t.enableVoice,
                  busy: enabling === 'busy',
                  disabled: !!needs.body,
                  run: () => void enable(),
              }
        : running
          ? { label: t.imprinting(job?.percent ?? null), run: () => undefined, busy: true }
          : {
                label: working === 'imprint' ? t.starting : anyway ? t.imprintAnyway : t.imprint,
                busy: working === 'imprint',
                disabled: otherRunning,
                run: () => void start(),
            };
    // The button at the bottom of the window is the one that decides here: by the key of its state, not every frame.
    const primaryKey = `${primary.label}|${primary.busy}|${primary.disabled}|${primary.done}|${name}|${anyway}|${voiceTight}`;
    const latest = useRef(primary);
    latest.current = primary;
    useEffect(() => {
        setPrimary({ ...latest.current, run: () => latest.current.run() });
    }, [primaryKey]);
    useEffect(() => () => setPrimary(null), []);

    if (voice)
        return (
            <>
                <h3 class="k-h3">{t.readyVoice(voice.name)}</h3>
                <p class="k-set-voice-note">{voice.refSeconds ? t.voiceTakenFrom(fixed1(voice.refSeconds)) : t.voiceTakenFromUnknown}</p>
                {voice.samples.length > 0 && (
                    <RowGroup>
                        {voice.samples.map((sample) => (
                            <Row
                                key={sample.n}
                                title={sample.text}
                                end={<ListenButton size="sm" id={`sample:${voice.id}:${sample.n}`} label={sample.text} load={() => gate.sampleAudio(voice.id, sample.n)} />}
                            />
                        ))}
                    </RowGroup>
                )}
                {enabling === 'done' && speakerHub() && !pendingNote ? (
                    <HubVoice />
                ) : enabling === 'done' ? (
                    <p class="k-set-voice-note is-ok" role="status">
                        {pendingNote ?? byMode(t.speaksYourVoiceSpeaker, t.speaksYourVoiceVoice)} {speakerHub() ? t.restoreOldComputer : t.restoreOld}
                    </p>
                ) : needs.body ? (
                    <div class="k-set-voice-form">{needs.body}</div>
                ) : null}
                {enabling === 'busy' && <p class="k-set-voice-note">{t.modelLoading}</p>}
                {voiceTight && enabling !== 'busy' && <Note tone="warn">{t.voiceNotEnabled(voiceTight)}</Note>}
                {problem && <Note tone="danger">{problem}</Note>}
                <div class="k-chips">
                    <Button
                        onClick={() => {
                            setPutAside(lab.job?.id ?? null);
                            setEnabling(null);
                            setVoiceTight(null);
                            setPendingNote(null);
                            needs.close();
                        }}
                    >
                        {t.another}
                    </Button>
                </div>
            </>
        );

    return (
        <>
            <Field label={t.nameLabel}>
                {(id) => <Input id={id} maxLength={60} value={name} disabled={job?.state === 'running'} onInput={(event) => setName((event.target as HTMLInputElement).value)} />}
            </Field>

            <RowGroup>
                <Row title={t.memory} sub={byMode(t.memoryNoteSpeaker, t.memoryNoteVoice)(gb(need), gb(memory.reserveMb))} value={t.memoryFree(gb(memory.poolMb), gb(memory.totalMb))} />
            </RowGroup>

            {job?.state === 'running' ? (
                <>
                    <JobLine label={job.label} percent={job.percent} memoryMb={job.memoryMb} />
                    <div class="k-chips">
                        <Button onClick={() => void act('stop', () => gate.stopVoiceJob())}>{t.stopJob}</Button>
                    </div>
                </>
            ) : (
                <>
                    {job && job.state !== 'done' && job.error && <Note tone="danger">{job.error}</Note>}
                    {card && anyway && <Note tone="warn">{t.askAnyway(warned ?? tightText)}</Note>}
                    <p class="k-set-voice-note">{t.imprintAbout(title)}</p>
                    {lab.job?.state === 'running' && <p class="k-set-voice-note">{waitFor(lab, lab.job)}</p>}
                </>
            )}
        </>
    );
}

/**
 * The voice is on at this computer, and the speaker hub speaks it only while it takes this computer's voice: what the
 * speaker speaks now (read through the pass), and one press to make it this voice. Without it the wizard said «Колонка
 * говорит вашим голосом» while the speaker still spoke Alice's.
 */
function HubVoice() {
    const t = tr.voiceLab;
    const [hub, setHub] = useState<HomeVoice | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        api.homeVoice()
            .then((view) => alive && setHub(view))
            .catch((error) => alive && setProblem(problemOf(error)));
        return () => {
            alive = false;
        };
    }, []);
    const use = async () => {
        setBusy(true);
        setProblem(null);
        try {
            setHub(await api.setHomeVoice('computer'));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const said = !hub ? null : hub.chosen === 'computer' ? t.speaksYourVoiceSpeaker : hub.offered ? t.hubVoiceAlice : t.hubVoiceNotGiven;
    return (
        <>
            {said && (
                <p class={`k-set-voice-note${hub?.chosen === 'computer' ? ' is-ok' : ''}`} role="status">
                    {said} {t.restoreOldComputer}
                </p>
            )}
            {hub && hub.offered && hub.chosen !== 'computer' && can('models.manage') && (
                <div class="k-chips">
                    <Button kind="dark" busy={busy} onClick={() => void use()}>
                        {t.hubVoiceUse}
                    </Button>
                </div>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

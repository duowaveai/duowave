// «Как говорить с DuoWave» (docs/plans/mic-mode.md, «Выбор»): через колонку с Алисой или микрофоном этого компьютера.
// The choice is the computer gateway's: the device page keeps it (TalkChoice), and with the microphone chosen a list of
// readiness says what is still missing (Readiness). «Голос и слух» (docs/plans/one-interface.md, stage 6; board
// `SetVoice`) holds the part «Микрофон и клавиша»: which microphone listens, its check, the sound's output and the
// talk key with its modes (MicKeySection and its two windows). Everything here is laid out with the kit.

import { useEffect, useRef, useState } from 'preact/hooks';

import { KeyActivation, ModelsView, TalkVoiceChange, TalkVoiceView, VoiceInput, api, can, problemOf } from '../api';
import { IconMic } from '../icons';
import { tr } from '../i18n';
import { KCheck, KComputer, KMic, KSpeaker } from '../kit/icons';
import { Button, ChoiceCard, Choices, Field, Note, Row, RowGroup, Section, Select, Tile, Toggle } from '../kit/parts';
import { Recorder, recordingSupport } from '../recorder';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { Sheet, WinSection } from '../ui/sheet';
import { noteVoiceInput, useOnComputer } from '../voice-input';
import { startRecorder } from '../voice/mic';
import { AudioDevice, audioDevices, chosenInput, chosenOutput, outputChoosable, setChosenInput, setChosenOutput } from '../voice/devices';
import {
    callMarks,
    callMarksVolume,
    micSounds,
    micSoundsVolume,
    playTone,
    rerouteTones,
    setCallMarks,
    setCallMarksVolume,
    setMicSounds,
    setMicSoundsVolume,
} from '../voice/tones';
import { DEFAULT_TALK_KEY, TalkKey, keyFromName, keyLabel, keyName, recordTalkKey, same, sentence, setTalkKey, useTalkKeyChoice } from '../voice/talk-key';
import { readAppVoice, useAppVoice } from '../voice/app-voice';
import { useDictation } from '../voice/dictation';
import { keysClash } from '../voice/key-clash';
import { VIA } from '../via';
import { languageName, localAsrNeedsCard, useLocalAsr } from './local-asr';
import { KKeyboard } from './voice-icons';
import { setStripSpeaker, useStripSpeaker } from '../voice/strip-speaker';
import '../kit/areas/set-dictation.css';
import '../kit/areas/set-voice.css';

/** Выбор есть только у шлюза на компьютере: у шлюза на самой колонке и у её помощника — колонка. */
export function useTalkChoiceHere(): boolean {
    const panel = usePanel();
    return panel.health?.placement?.role !== 'station' && panel.role.role !== 'helper';
}

/** Записать выбор: шлюз переходит в «Своё» и запирает его или возвращает прежний режим; пульт перечитает сам. */
async function choose(input: VoiceInput): Promise<void> {
    const chosen = await api.setTalkInput(input);
    noteVoiceInput(chosen.input);
}

const toComputer = () => ({
    title: tr.voiceInput.toComputerTitle,
    text: tr.voiceInput.toComputerText,
    ok: tr.voiceInput.toComputerOk,
});
const toStation = () => ({
    title: tr.voiceInput.toStationTitle,
    text: tr.voiceInput.toStationText,
    ok: tr.voiceInput.toStationOk,
});

/** The choice of the device page: two cards, the chosen one ringed; a change asks first. Without the right, only what is chosen. */
export function TalkChoice() {
    const t = tr.voiceInput;
    const computer = useOnComputer();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const may = can('station.mode');
    const current: VoiceInput = computer ? 'computer' : 'station';
    const pick = async (input: VoiceInput) => {
        if (input === current) return;
        if (!(await ask(input === 'computer' ? toComputer() : toStation()))) return;
        setBusy(true);
        setProblem(null);
        try {
            await choose(input);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const options = [
        { input: 'computer' as const, title: t.optionComputerTitle, sub: t.optionComputerSub, icon: <KComputer size={18} /> },
        { input: 'station' as const, title: t.optionStationTitle, sub: t.optionStationSub, icon: <KSpeaker size={18} /> },
    ];
    return (
        <>
            <Choices label={t.howToTalk}>
                {options.map((option) => (
                    <ChoiceCard
                        key={option.input}
                        selected={current === option.input}
                        disabled={busy || !may}
                        onClick={() => void pick(option.input)}
                        title={option.title}
                        sub={option.sub}
                    >
                        <Tile>{option.icon}</Tile>
                    </ChoiceCard>
                ))}
            </Choices>
            {!may && <p class="k-sub">{t.adminChooses}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

interface Ready {
    key: string;
    title: string;
    ok: boolean;
    /** What is there now: «Распознаёт этот компьютер», «Свой голос не выбран». */
    state: string;
    /** Where to go when it is not ready. */
    fix?: { label: string; go: () => void };
}

/** Ready or not: a filled round mark with a tick, or an empty ring. */
function ReadyMark({ ok }: { ok: boolean }) {
    return <span class={`k-set-voice-mark${ok ? ' is-on' : ''}`}>{ok && <KCheck size={12} />}</span>;
}

/**
 * Readiness of the mode «Микрофон»: hearing, voice, thinking. It reads the voice again while it is shown: the server of
 * an own voice does not start at once. `onGo` closes what holds it before a fix leads elsewhere.
 */
export function Readiness({ onGo }: { onGo?: () => void }) {
    const t = tr.voiceInput;
    const panel = usePanel();
    const [models, setModels] = useState<ModelsView | null>(null);
    const [local] = useLocalAsr();
    const version = panel.version;
    useEffect(() => {
        if (!can('station.view')) return;
        let alive = true;
        const read = () =>
            api
                .models()
                .then((view) => alive && setModels(view))
                .catch(() => undefined);
        void read();
        const timer = window.setInterval(() => void read(), 4000);
        return () => {
            alive = false;
            window.clearInterval(timer);
        };
    }, [version]);
    const go = (section: string, tab: string) => () => {
        onGo?.();
        panel.go(section, tab);
    };
    const health = panel.health;
    const hears = !!health?.speech && health.speech.asr !== 'off';
    const preparing = localAsrNeedsCard(local);
    // A language of the home no model here knows: hearing works, but it will not understand this language.
    const neededFor = local?.language && local.needs ? local.language : null;
    const needed = local?.needs && neededFor ? (models?.asr.find((card) => card.model === local.needs)?.title ?? local.needs) : null;
    const brain = health?.brain;
    const thinks = !!brain && brain.provider !== 'none';
    const ownVoice = models?.voice === 'own' && !!models.ttsActive.modelId;
    const items: Ready[] = [
        {
            key: 'hear',
            title: t.hearTitle,
            ok: hears && !preparing && !needed,
            state: preparing ? t.hearPreparing : !hears ? t.hearOff : needed && neededFor ? t.hearNeeds(languageName(neededFor), needed) : t.hearOk,
            fix: preparing ? undefined : !hears ? { label: t.hearFix, go: go('settings', 'hearing') } : needed ? { label: t.hearNeedsFix, go: go('settings', 'hearing') } : undefined,
        },
        {
            key: 'voice',
            title: t.voiceTitle,
            ok: ownVoice && !!models?.ttsUp,
            state: !models ? t.voiceChecking : !ownVoice ? t.voiceNotChosen : models.ttsUp ? t.voiceReady : t.voiceStarting,
            fix: models && !ownVoice ? { label: t.voiceFix, go: go('character', 'voice') } : undefined,
        },
        {
            key: 'brain',
            title: t.brainTitle,
            ok: thinks,
            state: thinks ? (brain.profiles?.fast?.model ?? brain.models.fast) || t.brainChosen : t.brainNone,
            fix: thinks ? undefined : { label: t.brainFix, go: go('character', 'brain') },
        },
    ];
    const ready = items.every((item) => item.ok);
    return (
        <>
            <RowGroup label={t.readinessLabel}>
                {items.map((item) => (
                    <Row
                        key={item.key}
                        icon={<ReadyMark ok={item.ok} />}
                        title={item.title}
                        sub={item.state}
                        end={
                            item.fix && (
                                <Button size="sm" onClick={item.fix.go}>
                                    {item.fix.label}
                                </Button>
                            )
                        }
                    />
                ))}
            </RowGroup>
            <p class="k-sub">{ready ? t.allReady : t.whenReady}</p>
        </>
    );
}

/** The microphone check allowed the microphone: the choice of devices reads their names again. */
const MIC_ALLOWED = 'duowave:mic-allowed';

/** Inputs and outputs of sound by name; they come with names once the microphone was allowed. */
export function useAudioDevices(): { inputs: AudioDevice[]; outputs: AudioDevice[] } {
    const [devices, setDevices] = useState<{ inputs: AudioDevice[]; outputs: AudioDevice[] }>({ inputs: [], outputs: [] });
    useEffect(() => {
        if (!recordingSupport().ok) return;
        const load = () => void audioDevices().then(setDevices).catch(() => undefined);
        load();
        navigator.mediaDevices.addEventListener?.('devicechange', load);
        window.addEventListener(MIC_ALLOWED, load);
        return () => {
            navigator.mediaDevices.removeEventListener?.('devicechange', load);
            window.removeEventListener(MIC_ALLOWED, load);
        };
    }, []);
    return devices;
}

/**
 * Which microphone listens (the owner, 28.11: another one can be chosen right on the step «Микрофон»): «как в системе»
 * or a chosen one. With the app's ear the choice is the app's: it listens with it even with the window closed, and the
 * window's check takes the same microphone by its name. Without the ear it is this window's microphone.
 */
export function useMicChoice(onPick?: () => void) {
    const voice = useAppVoice();
    const inApp = !!voice?.port && !!voice.here && (voice.inputs?.length ?? 0) > 0;
    const { inputs: devices } = useAudioDevices();
    const [input, setInput] = useState(chosenInput());
    const [problem, setProblem] = useState<string | null>(null);
    // The window checks the microphone the app listens with: the browser knows it by the same name.
    const windowTo = (name: string) => {
        const same = devices.find((device) => device.label === name);
        setChosenInput(same?.id ?? '');
        setInput(same?.id ?? '');
    };
    const pickApp = (name: string) => {
        setProblem(null);
        onPick?.();
        windowTo(name);
        void api
            .setTalkVoice({ input: name || null })
            .then(() => readAppVoice())
            .catch((error) => setProblem(problemOf(error)));
    };
    const pickHere = (id: string) => {
        onPick?.();
        setChosenInput(id);
        setInput(id);
    };
    const named = devices.some((device) => !device.label.startsWith('🎙'));
    return {
        inApp,
        appChosen: voice?.input ?? '',
        appInputs: voice?.inputs ?? [],
        devices,
        input,
        named,
        problem,
        pickApp,
        pickHere,
        /** The computer's own voice stays in what this microphone hears: an answer is stopped by the key only. */
        hearsAnswer: inApp && !voice.cancelsEcho,
        /** The name of the microphone that listens now; empty — as the system says. */
        current: inApp ? (voice?.input ?? '') : (devices.find((device) => device.id === input)?.label ?? ''),
    };
}

/**
 * The microphone choice. `look` — the colours of the first steps (`onb`, their own canvas) or the kit's field (`panel`).
 */
export function MicPicker({ look = 'panel', onPick }: { look?: 'panel' | 'onb'; onPick?: () => void }) {
    const t = tr.voiceInput;
    const mic = useMicChoice(onPick);
    const select = (
        id: string | undefined,
        cls: string,
        disabled = false,
    ): preact.JSX.Element => (
        <select
            id={id}
            class={cls}
            value={mic.inApp ? mic.appChosen : mic.input}
            disabled={disabled}
            onChange={(event) => {
                const value = (event.target as HTMLSelectElement).value;
                if (mic.inApp) mic.pickApp(value);
                else mic.pickHere(value);
            }}
        >
            <option value="">{t.deviceAuto}</option>
            {mic.inApp
                ? mic.appInputs.map((name) => (
                      <option key={name} value={name}>
                          {name}
                      </option>
                  ))
                : mic.devices.map((device) => (
                      <option key={device.id} value={device.id}>
                          {device.label}
                      </option>
                  ))}
        </select>
    );
    const note = mic.inApp ? (mic.appChosen && mic.hearsAnswer ? t.micChosenPlain : null) : !mic.named && mic.devices.length > 0 ? t.namesAfterCheck : null;
    if (look === 'onb')
        return (
            <label class="flex flex-col gap-4">
                <span class="oc-mic-pick-title">{t.inputTitle}</span>
                {select(undefined, 'oc-mic-select', mic.inApp && !can('station.mode'))}
                {note && <span class="small oc-note">{note}</span>}
                {mic.problem && (
                    <span role="alert" class="small onb-problem">
                        {mic.problem}
                    </span>
                )}
            </label>
        );
    return (
        <Field label={t.inputTitle} note={note} error={mic.problem}>
            {(id) => select(id, 'k-select', mic.inApp && !can('station.mode'))}
        </Field>
    );
}

/** The level check: five seconds of the microphone's level, as heard by the panel. Nothing is kept or sent. */
function MicLevel() {
    const t = tr.voiceInput;
    const [level, setLevel] = useState<number | null>(null);
    const [heard, setHeard] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const recorder = useRef<Recorder | null>(null);
    const timer = useRef(0);
    const stop = () => {
        window.clearTimeout(timer.current);
        recorder.current?.cancel();
        recorder.current = null;
        setLevel(null);
    };
    useEffect(() => stop, []);
    const start = async () => {
        const support = recordingSupport();
        if (!support.ok) return setProblem(support.reason ?? t.micUnavailable);
        setProblem(null);
        setHeard(false);
        setLevel(0);
        try {
            // The microphone chosen above is the one checked.
            recorder.current = await startRecorder((db) => {
                const value = Math.max(0, Math.min(1, (db + 55) / 45));
                setLevel(value);
                if (value > 0.35) setHeard(true);
            });
            timer.current = window.setTimeout(stop, 5000);
            // The microphone is allowed: the devices have names now.
            window.dispatchEvent(new Event(MIC_ALLOWED));
        } catch (error) {
            setLevel(null);
            setProblem(error instanceof Error ? error.message : String(error));
        }
    };
    const on = level !== null;
    const share = Math.round((level ?? 0) * 100);
    return (
        <WinSection group>
            <div>
                <Row
                    title={on ? t.micCheckOn : heard ? t.micHeard : t.micCheckTitle}
                    sub={on ? undefined : t.micCheckIdle}
                    end={<Button onClick={() => (on ? stop() : void start())}>{on ? t.stop : t.check}</Button>}
                />
                <div class="k-set-voice-under is-flat">
                    <div class={`k-set-voice-meter${share > 92 ? ' is-loud' : ''}`} role="meter" aria-label={t.micLevel} aria-valuemin={0} aria-valuemax={100} aria-valuenow={share}>
                        <span style={{ width: `${share}%` }} />
                    </div>
                    {problem && (
                        <p class="k-set-voice-note is-error" role="alert">
                            {problem}
                        </p>
                    )}
                </div>
            </div>
        </WinSection>
    );
}

/** Where the sound goes, where the browser lets it be chosen; elsewhere the system says it. */
function OutputChoice() {
    const t = tr.voiceInput;
    const { outputs } = useAudioDevices();
    const [output, setOutput] = useState(chosenOutput());
    if (!outputChoosable() || outputs.length === 0)
        return (
            <WinSection title={t.outputTitle}>
                <p class="k-set-voice-note">{t.outputBySystem}</p>
            </WinSection>
        );
    return (
        <Field label={t.outputTitle}>
            {(id) => (
                <Select
                    id={id}
                    value={output}
                    onChange={(event) => {
                        const next = (event.target as HTMLSelectElement).value;
                        setChosenOutput(next);
                        setOutput(next);
                        rerouteTones();
                        playTone('heard');
                    }}
                >
                    <option value="">{t.deviceAuto}</option>
                    {outputs.map((device) => (
                        <option key={device.id} value={device.id}>
                            {device.label}
                        </option>
                    ))}
                </Select>
            )}
        </Field>
    );
}

/** The window «Микрофон»: which one listens, its check, where the sound goes. Its two sounds are on the page. */
export function MicWindow({ onClose }: { onClose: () => void }) {
    const t = tr.voiceInput;
    return (
        <Sheet title={t.micWindowTitle} about={t.micWindowAbout} icon={<KMic size={20} />} onClose={onClose}>
            <MicPicker />
            <MicLevel />
            <OutputChoice />
        </Sheet>
    );
}

/**
 * The talk key (voice/talk-key.ts): which one now and a change by pressing. While it waits for the press the former key
 * does not listen; Esc cancels. With the app's ear the key works in every program: it is kept by the gateway and the
 * app sets it in the system (К4). `listen` — the window was opened by «Изменить»: it waits for the press at once.
 */
export function TalkKeyChoice({ listen = false }: { listen?: boolean } = {}) {
    const t = tr.voiceInput;
    const key = useTalkKeyChoice();
    const [waiting, setWaiting] = useState(listen);
    const [problem, setProblem] = useState<string | null>(null);
    const voice = useAppVoice();
    const dictation = useDictation();
    const everywhere = !!voice?.port && voice.here;
    const pick = (next: TalkKey) => {
        // The dictation's key is not the talk key too: refused before the system is asked (it would say «занята»).
        if (dictation?.settings.on && keysClash(next, dictation.settings.key)) return setProblem(t.keyDictation);
        if (everywhere) {
            const name = keyName(next);
            if (!name) return setProblem(t.keyNotGlobal);
            void api
                .setTalkVoice({ key: name })
                .then(() => readAppVoice())
                .catch((error) => setProblem(problemOf(error)));
        }
        setTalkKey(next);
        setProblem(null);
    };
    useEffect(() => {
        if (!waiting) return;
        return recordTalkKey({
            picked: (next) => {
                pick(next);
                setWaiting(false);
            },
            problem: setProblem,
            cancel: () => setWaiting(false),
        });
    }, [waiting]);
    const label = keyLabel(key);
    return (
        <>
            <WinSection group>
                <div class="k-row k-set-voice-wrap">
                    <span class="k-row-main">
                        <span class="k-row-t">{waiting ? t.keyPress : t.keyNow}</span>
                        <span class="k-row-s">{waiting ? t.keyPressSub : keyLine(voice, (all) => (all ? t.keyEverywhere(label) : t.keyAbout(label)))}</span>
                    </span>
                    <span class="k-row-end">
                        <kbd class={`k-set-voice-key${waiting ? ' is-waiting' : ''}`}>{label}</kbd>
                        {!waiting && !same(key, DEFAULT_TALK_KEY) && <Button onClick={() => pick(DEFAULT_TALK_KEY)}>{t.keyDefault(keyLabel(DEFAULT_TALK_KEY))}</Button>}
                        <Button
                            onClick={() => {
                                setProblem(null);
                                setWaiting(!waiting);
                            }}
                        >
                            {waiting ? t.keyCancel : t.keyChange}
                        </Button>
                    </span>
                </div>
            </WinSection>
            {problem && <Note tone="danger">{problem}</Note>}
            {everywhere && voice?.keyTaken && <Note tone="danger">{t.keyTaken}</Note>}
            {!waiting && <KeyAccess />}
            {everywhere && voice && <KeyActivationChoice voice={voice} onProblem={setProblem} />}
        </>
    );
}

/** What the row under the key says beside it: the second key that works, and what a modifier alone still needs. */
export function KeyAccess({ small = false }: { small?: boolean } = {}) {
    const t = tr.voiceInput;
    const voice = useAppVoice();
    const key = keyLabel(useTalkKeyChoice());
    const [problem, setProblem] = useState<string | null>(null);
    if (!voice?.port || !voice.here) return null;
    const second = voice.keySpare ? keyFromName(voice.keySpare) : null;
    const spare = second ? keyLabel(second) : null;
    if (!voice.keyNeedsAccess) return spare ? <p class={small ? 'small' : 'k-set-voice-note'}>{t.keySpare(spare)}</p> : null;
    const allow = (): void =>
        void api
            .askPermission('accessibility')
            .then(() => readAppVoice())
            .catch((error) => setProblem(problemOf(error)));
    return (
        <div class="k-set-voice-key-access" role={problem ? 'alert' : undefined}>
            <span>{problem ?? sentence(t.keyNeedsAccess(key, spare ?? ''))}</span>
            <Button size="sm" onClick={allow}>
                {t.keyAllow}
            </Button>
        </div>
    );
}

const ACTIVATIONS: KeyActivation[] = ['hold_or_toggle', 'push_to_talk', 'toggle'];

/** How the key drives a thought: Handy's three modes, taken as they are (the owner, 27.11). */
const activationAbout = (mode: KeyActivation): string => {
    const t = tr.voiceInput;
    return mode === 'push_to_talk' ? t.activationPushToTalkAbout : mode === 'toggle' ? t.activationToggleAbout : t.activationHoldOrToggleAbout;
};

/** The key's line: where it is heard and that a tap calls; with another way chosen, that way's own words. */
function keyLine(voice: TalkVoiceView | null, common: (everywhere: boolean) => string): string {
    const here = !!voice?.port && voice.here;
    const way = here ? (voice.activation ?? 'hold_or_toggle') : 'hold_or_toggle';
    return way === 'hold_or_toggle' ? sentence(common(here && !voice.keyNeedsAccess)) : activationAbout(way);
}

function KeyActivationChoice({ voice, onProblem }: { voice: TalkVoiceView; onProblem: (problem: string) => void }) {
    const t = tr.voiceInput;
    const now = voice.activation ?? 'hold_or_toggle';
    const may = can('station.mode');
    const title = (mode: KeyActivation) => (mode === 'push_to_talk' ? t.activationPushToTalk : mode === 'toggle' ? t.activationToggle : t.activationHoldOrToggle);
    const change = (patch: TalkVoiceChange) =>
        void api
            .setTalkVoice(patch)
            .then(() => readAppVoice())
            .catch((error) => onProblem(problemOf(error)));
    return (
        <>
            <WinSection title={t.activationTitle}>
                <RadioRows
                    label={t.activationTitle}
                    value={now}
                    disabled={!may}
                    onPick={(mode) => change({ activation: mode })}
                    items={ACTIVATIONS.map((mode) => ({ id: mode, title: title(mode), sub: activationAbout(mode) }))}
                />
            </WinSection>
            {/* A tap is the call in «Держать или нажать», and a held key is ended by its release: only «Два нажатия» asks. */}
            {now === 'toggle' && <WinSection group>
                <ToggleRow title={t.autoEndTitle} text={t.autoEndText} on={voice.autoEnd ?? true} disabled={!may} onChange={(autoEnd) => change({ autoEnd })} />
            </WinSection>}
        </>
    );
}

/**
 * Rows to pick one of a few, each with its line under it: the key's modes, a voice's model. Arrows move between them;
 * the chosen one has a dark mark and a dark edge.
 */
export function RadioRows<T extends string>({
    items,
    value,
    onPick,
    label,
    disabled,
}: {
    items: Array<{ id: T; title: preact.ComponentChildren; sub?: preact.ComponentChildren; disabled?: boolean; under?: preact.ComponentChildren }>;
    value: T | null;
    onPick: (id: T) => void;
    label: string;
    disabled?: boolean;
}) {
    const step = (event: KeyboardEvent, at: number) => {
        // A button inside a row (install, stop) keeps its own keys.
        if (event.target !== event.currentTarget) return;
        const delta = event.key === 'ArrowDown' || event.key === 'ArrowRight' ? 1 : event.key === 'ArrowUp' || event.key === 'ArrowLeft' ? -1 : 0;
        if (event.key === ' ' || event.key === 'Enter') {
            event.preventDefault();
            const item = items[at];
            if (!disabled && !item.disabled) onPick(item.id);
            return;
        }
        if (!delta) return;
        event.preventDefault();
        const next = (event.currentTarget as HTMLElement).parentElement?.children[(at + delta + items.length) % items.length] as HTMLElement | undefined;
        next?.focus();
    };
    return (
        <div class="k-group k-set-voice-group" role="radiogroup" aria-label={label} aria-disabled={disabled || undefined}>
            {items.map((item, at) => {
                const on = item.id === value;
                const off = disabled || item.disabled;
                return (
                    <div
                        key={item.id}
                        role="radio"
                        aria-checked={on}
                        aria-disabled={off || undefined}
                        tabIndex={on || (value === null && at === 0) ? 0 : -1}
                        class="k-row is-top k-set-voice-choice"
                        onClick={() => !off && onPick(item.id)}
                        onKeyDown={(event) => step(event, at)}
                    >
                        <span class={`k-set-voice-mark${on ? ' is-on' : ''}`}>{on && <KCheck size={12} />}</span>
                        <div class="k-row-main">
                            <span class="k-row-t">{item.title}</span>
                            {item.sub && <span class="k-row-s">{item.sub}</span>}
                            {item.under}
                        </div>
                    </div>
                );
            })}
        </div>
    );
}

/** A row with a switch: its title, a line under it, the switch. */
function ToggleRow({ title, text, on, disabled = false, onChange }: { title: string; text: preact.ComponentChildren; on: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
    return <Row title={title} sub={text} end={<Toggle checked={on} label={title} disabled={disabled} onChange={onChange} />} />;
}

/** The switch's words, and below them, small, that it is an experiment. */
function WordText({ on }: { on: boolean }) {
    const t = tr.voiceInput;
    return (
        <>
            {on ? t.wordOnText : t.wordText}
            <span class="k-row-note">{t.wordExperimental}</span>
        </>
    );
}

/**
 * «Микрофон всегда включён» (docs/plans/audio-interface-3.md, К10) beside «Слово-активатор» in «Слух»: the computer
 * waits for an activator app's word as a speaker does. Only in the app on this computer, once such an app stands.
 */
export function AlwaysMicRow() {
    const t = tr.voiceInput;
    const voice = useAppVoice();
    if (!voice?.port || !voice.here || !(voice.wordApp || voice.word)) return null;
    const change = (word: boolean) =>
        void api
            .setTalkVoice({ word })
            .then(() => readAppVoice())
            .catch(() => undefined);
    return <ToggleRow title={t.wordTitle} text={<WordText on={voice.word} />} on={voice.word} disabled={!can('station.mode')} onChange={change} />;
}

/**
 * «Различать голоса» (docs/plans/voices-apart.md) in «Слух»: whose voice a phrase was said in, so that a talk in the
 * room and a TV stay out of tasks. Shown on every hub that judges voices: a server has no microphone of its own, but the
 * phones talk through it.
 */
export function VoicesApartRow() {
    const t = tr.voiceInput;
    const voice = useAppVoice();
    if (voice?.voices === undefined) return null;
    const change = (voices: boolean) =>
        void api
            .setTalkVoice({ voices })
            .then(() => readAppVoice())
            .catch(() => undefined);
    return <ToggleRow title={t.voicesTitle} text={t.voicesText} on={voice.voices} disabled={!can('station.mode')} onChange={change} />;
}

/**
 * «Не слышать свой голос» (docs/plans/echo-canceller.md) in «Слух»: the app's own echo canceller. Not shown where the
 * system cancels: on a Mac it is there only while a microphone is chosen by name. On Windows and Linux always, off and
 * marked as an experiment.
 */
export function OwnVoiceRow() {
    const t = tr.voiceInput;
    const voice = useAppVoice();
    const canceller = voice?.canceller;
    if (!voice?.here || !canceller || (voice.cancelsEcho && !canceller.works)) return null;
    const change = (on: boolean) =>
        void api
            .setTalkVoice({ canceller: on })
            .then(() => readAppVoice())
            .catch(() => undefined);
    const text = (
        <>
            {t.selfText}
            {canceller.trial && <span class="k-row-note">{t.wordExperimental}</span>}
        </>
    );
    return <ToggleRow title={t.selfTitle} text={text} on={canceller.on} disabled={!can('station.mode')} onChange={change} />;
}

/** The window «Клавиша разговора»: the key and, with the app's ear, how it works. Opened by «Изменить», it listens at once. */
export function KeyWindow({ onClose }: { onClose: () => void }) {
    return (
        <Sheet title={tr.voiceInput.keyTitle} icon={<KKeyboard size={20} />} onClose={onClose}>
            <TalkKeyChoice listen />
        </Sheet>
    );
}

/**
 * Голос компьютера (docs/plans/audio-interface-3.md, «К5»): the DuoWave app on this Mac hears and speaks itself — with
 * the window closed, by the key from any program; «Готово» is said by the computer. Here: whether it is ready, the
 * sounds, cutting in by voice after the echo check, the island over the windows and the word. `inPage`: the card is
 * a window of «Голос и слух», whose page has the sounds' and the island's switches itself, so they are not repeated.
 */
export function AppVoiceCard({ inPage = false }: { inPage?: boolean }) {
    const t = tr.voiceInput;
    const voice = useAppVoice();
    const speakerOnStrip = useStripSpeaker();
    const [checking, setChecking] = useState(false);
    const [checked, setChecked] = useState<string | null>(null);
    if (!voice?.port) return null;
    const admin = can('station.mode');
    const change = (patch: TalkVoiceChange) =>
        void api
            .setTalkVoice(patch)
            .then(() => readAppVoice())
            .catch(() => undefined);
    const status = voice.access === 'denied' ? t.appNoAccess : voice.busy ? t.appBusy : t.appReady;
    // A voice cuts the answer from the start, where the system takes the computer's own sound out of the microphone, until
    // the check or its own answers show that the computer hears itself.
    const hearsItself = voice.echo ? !voice.echo.ok : !!voice.state.hearsItself;
    const canBarge = voice.cancelsEcho && !hearsItself;
    const echoText = checked ?? (hearsItself ? t.echoHeard : voice.echo ? t.echoOk : t.echoText);
    const check = async () => {
        setChecking(true);
        setChecked(null);
        try {
            const result = await api.voiceCheck();
            setChecked(result.ok ? t.echoOk : t.echoHeard);
        } catch (error) {
            setChecked(problemOf(error));
        } finally {
            setChecking(false);
            void readAppVoice();
        }
    };
    return (
        <RowGroup>
            <Row icon={<Tile><KComputer size={16} /></Tile>} title={t.appTitle} sub={status} />
            {!inPage && <ToggleRow title={t.micSoundsTitle} text={t.micSoundsText} on={voice.sounds} disabled={!admin} onChange={(sounds) => change({ sounds })} />}
            <Row
                title={t.echoTitle}
                sub={echoText}
                end={
                    <Button busy={checking} disabled={!admin || !voice.here} onClick={() => void check()}>
                        {checking ? t.echoChecking : t.echoButton}
                    </Button>
                }
            />
            <ToggleRow
                title={t.bargeTitle}
                text={canBarge ? t.bargeText : hearsItself ? t.echoHeard : t.bargeNoEcho}
                on={voice.bargeIn && canBarge}
                disabled={!admin || !canBarge}
                onChange={(bargeIn) => change({ bargeIn })}
            />
            <ToggleRow title={t.aloudTitle} text={t.aloudText} on={voice.aloud ?? true} disabled={!admin} onChange={(aloud) => change({ aloud })} />
            <ToggleRow
                title={t.afterAnswerTitle}
                text={t.afterAnswerText}
                on={voice.afterAnswer ?? false}
                disabled={!admin}
                onChange={(afterAnswer) => change({ afterAnswer })}
            />
            <ToggleRow
                title={t.stepNewsTitle}
                text={t.stepNewsText}
                on={(voice.stepNews ?? false) && voice.aloud !== false}
                disabled={!admin || voice.aloud === false}
                onChange={(stepNews) => change({ stepNews })}
            />
            {voice.programQuestions !== undefined && (
                <ToggleRow
                    title={t.programQuestionsTitle}
                    text={t.programQuestionsText}
                    on={voice.programQuestions && voice.aloud !== false}
                    disabled={!admin || voice.aloud === false}
                    onChange={(programQuestions) => change({ programQuestions })}
                />
            )}
            {!inPage && <ToggleRow title={t.stripTitle} text={t.stripText} on={voice.strip} disabled={!admin} onChange={(on) => change({ strip: on })} />}
            {voice.strip && <ToggleRow title={t.stripSpeakerTitle} text={t.stripSpeakerText} on={speakerOnStrip} onChange={setStripSpeaker} />}
            {(voice.wordApp || voice.word) && (
                <ToggleRow title={t.wordTitle} text={<WordText on={voice.word} />} on={voice.word} disabled={!admin} onChange={(word) => change({ word })} />
            )}
        </RowGroup>
    );
}

/** A volume in percent. While it is dragged, the row shows where it stands; let go, it is kept. */
function VolumeRow({ label, volume, disabled, onChange }: { label: string; volume: number; disabled: boolean; onChange: (volume: number) => Promise<void> }) {
    const [moving, setMoving] = useState<number | null>(null);
    const shown = moving ?? volume;
    const at = (event: Event) => Number((event.currentTarget as HTMLInputElement).value);
    return (
        <div class="k-row k-set-voice-wrap">
            <span class="k-row-main">
                <span class="k-row-t">{label}</span>
                <span class="k-row-s">{tr.voiceInput.soundsVolumeOf(shown)}</span>
            </span>
            <span class="k-row-end">
                <input
                    type="range"
                    class="k-set-dict-volume"
                    min={0}
                    max={100}
                    step={5}
                    value={shown}
                    aria-label={label}
                    aria-valuetext={tr.voiceInput.soundsVolumeOf(shown)}
                    disabled={disabled}
                    onInput={(event) => setMoving(at(event))}
                    onChange={(event) => void onChange(at(event)).finally(() => setMoving(null))}
                />
            </span>
        </div>
    );
}

/**
 * «Микрофон и клавиша» of «Голос и слух» (board `SetVoice`): the microphone that listens (its window holds the choice,
 * the check and the sound's output) and the talk key (its window: the key and how it works), the talk's sounds and, with
 * the app's own ear, the island. Only where this window can listen: not through the station's window, not in a browser
 * without a microphone.
 */
export function MicKeySection() {
    const t = tr.voiceInput;
    const [open, setOpen] = useState<'mic' | 'key' | 'app' | null>(null);
    const mic = useMicChoice();
    const key = useTalkKeyChoice();
    const voice = useAppVoice();
    const [ownSounds, setOwnSounds] = useState(micSounds());
    const [ownVolume, setOwnVolume] = useState(micSoundsVolume());
    const [ownMarks, setOwnMarks] = useState(callMarks());
    const [ownMarksVolume, setOwnMarksVolume] = useState(callMarksVolume());
    const everywhere = !!voice?.port && voice.here;
    if (VIA || !recordingSupport().ok) return null;
    // One switch and one volume for the talk's sounds (owner 06.12, on and at full volume by default), one more of each
    // for a call's marks (owner 26.12): this window's own (kept in the browser) and, with the app's ear, the gateway's.
    const sounds = everywhere ? voice.sounds : ownSounds;
    const volume = everywhere ? (voice.soundVolume ?? 100) : ownVolume;
    const marks = everywhere ? voice.marks : ownMarks;
    const marksVolume = everywhere ? (voice.marksVolume ?? 100) : ownMarksVolume;
    const change = async (next: TalkVoiceChange) => {
        if (!everywhere) return;
        await api
            .setTalkVoice(next)
            .then(() => readAppVoice())
            .catch(() => undefined);
    };
    const changeVolume = (soundVolume: number) => {
        setMicSoundsVolume(soundVolume);
        setOwnVolume(soundVolume);
        return change({ soundVolume });
    };
    const changeSounds = (on: boolean) => {
        setMicSounds(on);
        setOwnSounds(on);
        if (on) playTone('listen');
        void change({ sounds: on });
    };
    const changeMarks = (on: boolean) => {
        setCallMarks(on);
        setOwnMarks(on);
        if (on) playTone('markYours');
        void change({ marks: on });
    };
    const changeMarksVolume = (volume: number) => {
        setCallMarksVolume(volume);
        setOwnMarksVolume(volume);
        playTone('markYours');
        return change({ marksVolume: volume });
    };
    const mayChange = !everywhere || can('station.mode');
    return (
        <Section title={t.sectionTitle} group>
            <Row
                compact
                icon={
                    <Tile>
                        <KMic size={16} />
                    </Tile>
                }
                title={t.inputTitle}
                value={mic.current || t.micAuto}
                onClick={() => setOpen('mic')}
            />
            <div class="k-row k-set-voice-wrap">
                <Tile>
                    <KKeyboard size={16} />
                </Tile>
                <span class="k-row-main">
                    <span class="k-row-t">{t.keyTitle}</span>
                    <span class="k-row-s">{keyLine(voice, (all) => (all ? t.keyRowEverywhere : t.keyRowWindow))}</span>
                </span>
                <span class="k-row-end">
                    <kbd class="k-set-voice-key">{keyLabel(key)}</kbd>
                    <Button size="sm" onClick={() => setOpen('key')}>
                        {t.keyChange}
                    </Button>
                </span>
            </div>
            <Row
                title={t.micSoundsTitle}
                sub={t.micSoundsText}
                end={<Toggle checked={sounds} label={t.micSoundsTitle} disabled={!mayChange} onChange={changeSounds} />}
            />
            {sounds && <VolumeRow label={t.soundsVolume} volume={volume} disabled={!mayChange} onChange={changeVolume} />}
            {/* A gateway older than the marks says nothing of them. */}
            {marks !== undefined && (
                <Row
                    title={t.marksTitle}
                    sub={t.marksText}
                    end={<Toggle checked={marks} label={t.marksTitle} disabled={!mayChange} onChange={changeMarks} />}
                />
            )}
            {marks && <VolumeRow label={t.marksVolume} volume={marksVolume} disabled={!mayChange} onChange={changeMarksVolume} />}
            {/* The island over the windows has its switch right here (owner 05.12: it was not found inside «Голос
                компьютера»); cutting in by voice, the word and the speaker on the island are in that window. */}
            {everywhere && (
                <Row
                    title={t.stripTitle}
                    sub={t.stripText}
                    end={
                        <Toggle
                            checked={voice.strip}
                            label={t.stripTitle}
                            disabled={!can('station.mode')}
                            onChange={(strip) =>
                                void api
                                    .setTalkVoice({ strip })
                                    .then(() => readAppVoice())
                                    .catch(() => undefined)
                            }
                        />
                    }
                />
            )}
            {everywhere && <Row compact title={t.appCardTitle} sub={t.appRowSub} onClick={() => setOpen('app')} />}
            {open === 'mic' && <MicWindow onClose={() => setOpen(null)} />}
            {open === 'key' && <KeyWindow onClose={() => setOpen(null)} />}
            {open === 'app' && (
                <Sheet title={t.appCardTitle} icon={<KMic size={20} />} onClose={() => setOpen(null)}>
                    <AppVoiceCard inPage />
                </Sheet>
            )}
        </Section>
    );
}

/**
 * The empty desk's «Микрофон этого компьютера» (screens/desk-start.tsx): whether this computer can take the talk, and
 * the start of it, asked first as the settings ask it.
 */
export function useMicFirst(): { here: boolean; busy: boolean; problem: string | null; start: () => Promise<void> } {
    const here = useTalkChoiceHere() && can('station.mode');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const start = async () => {
        if (!(await ask(toComputer()))) return;
        setBusy(true);
        setProblem(null);
        try {
            await choose('computer');
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return { here, busy, problem, start };
}

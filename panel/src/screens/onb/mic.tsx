// «Доступы»: the sound, compact (owner, 19.12: no model yet at this step, so the microphone's level is shown here and the
// microphone and the speakers are changed right away). Row one is the microphone: its choice and the level check, as in
// «Настройки» → «Микрофон». Row two is the output: its choice and a short chime on it. Nothing is recorded or sent.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api } from '../../api';
import { tr } from '../../i18n';
import { Card } from '../../kit/parts';
import { Recorder, recordingSupport } from '../../recorder';
import { MicProblem } from '../../ui/permissions';
import { readAppVoice, useAppVoice } from '../../voice/app-voice';
import { chosenOutput, outputChoosable, routeContext, setChosenOutput } from '../../voice/devices';
import { startRecorder } from '../../voice/mic';
import { useAudioDevices, useMicChoice } from '../voice-input';
import '../../ui/onb-access.css';

/** Сколько слушает проверка. */
const CHECK_MS = 8_000;
/** Микрофон разрешён: у устройств теперь есть названия (voice-input.tsx слушает это событие). */
const MIC_ALLOWED = 'duowave:mic-allowed';

function MicGlyph() {
    return (
        <svg viewBox="0 0 20 20" aria-hidden="true">
            <rect x="7" y="2.5" width="6" height="10" rx="3" fill="none" stroke="currentColor" stroke-width="1.6" />
            <path d="M4.5 9.5a5.5 5.5 0 0 0 11 0M10 15v2.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
    );
}

function SpeakerGlyph() {
    return (
        <svg viewBox="0 0 20 20" aria-hidden="true">
            <path d="M3.5 7.5h3L11 4v12l-4.5-3.5h-3z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" />
            <path d="M14 7.2a4 4 0 0 1 0 5.6M16.2 5a7 7 0 0 1 0 10" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
    );
}

/** The same two notes the app plays, here in the window: where there is no app's ear (a browser). */
function chimeHere(): void {
    try {
        const context = new AudioContext();
        routeContext(context);
        const notes: [number, number, number][] = [
            [660, 0, 0.25],
            [990, 0.25, 0.4],
        ];
        for (const [hz, at, length] of notes) {
            const tone = context.createOscillator();
            const gain = context.createGain();
            tone.frequency.value = hz;
            const start = context.currentTime + at;
            gain.gain.setValueAtTime(0.0001, start);
            gain.gain.exponentialRampToValueAtTime(0.3, start + 0.01);
            gain.gain.exponentialRampToValueAtTime(0.0001, start + length);
            tone.connect(gain).connect(context.destination);
            tone.start(start);
            tone.stop(start + length);
        }
        window.setTimeout(() => void context.close(), 1000);
    } catch {
        // No sound here: nothing to check.
    }
}

/** Which output plays: the app's ear by name, else this window's (where the browser lets it choose). */
function useOutputChoice() {
    const voice = useAppVoice();
    const { outputs: devices } = useAudioDevices();
    const appOutputs = voice?.port && voice.here ? (voice.outputs ?? []) : [];
    const inApp = appOutputs.length > 0;
    const [here, setHere] = useState(chosenOutput());
    const [problem, setProblem] = useState<string | null>(null);
    const pick = (value: string) => {
        setProblem(null);
        if (inApp) {
            // The window's own sounds go the same way: the browser knows the device by the same name.
            const same = devices.find((device) => device.label === value);
            setChosenOutput(same?.id ?? '');
            setHere(same?.id ?? '');
            void api
                .setTalkVoice({ output: value || null })
                .then(() => readAppVoice())
                .catch((error) => setProblem(error instanceof Error ? error.message : String(error)));
        } else {
            setChosenOutput(value);
            setHere(value);
        }
    };
    const options = inApp
        ? appOutputs.map((name) => ({ id: name, label: name }))
        : outputChoosable()
          ? devices.map((device) => ({ id: device.id, label: device.label }))
          : [];
    return { inApp, value: inApp ? (voice?.output ?? '') : here, options, pick, problem };
}

export function MicCheck() {
    const t = tr.onbComputer.mic;
    const [level, setLevel] = useState<number | null>(null);
    const [heard, setHeard] = useState(false);
    const [chimed, setChimed] = useState(false);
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
    const mic = useMicChoice(stop);
    const output = useOutputChoice();
    const start = async () => {
        const support = recordingSupport();
        if (!support.ok) return setProblem(support.reason ?? t.unavailable);
        setProblem(null);
        setHeard(false);
        setLevel(0);
        try {
            recorder.current = await startRecorder((db) => {
                const value = Math.max(0, Math.min(1, (db + 55) / 45));
                setLevel(value);
                if (value > 0.35) setHeard(true);
            });
            timer.current = window.setTimeout(stop, CHECK_MS);
            window.dispatchEvent(new Event(MIC_ALLOWED));
        } catch (error) {
            setLevel(null);
            setProblem(error instanceof Error ? error.message : String(error));
        }
    };
    const listen = () => {
        setProblem(null);
        setChimed(true);
        if (output.inApp) void api.voiceChime().catch((error) => setProblem(error instanceof Error ? error.message : String(error)));
        else chimeHere();
    };
    const on = level !== null;
    const percent = Math.round((level ?? 0) * 100);
    const micValue = mic.inApp ? mic.appChosen : mic.input;
    const status = heard ? t.heard : on ? t.listening : chimed ? t.chimed : t.idle;
    const wrong = problem ?? mic.problem ?? output.problem;
    return (
        <Card class="oa-sound">
            <div class="oa-sound-row">
                <span class="oa-sound-glyph">
                    <MicGlyph />
                </span>
                <select
                    class="oc-mic-select oa-sound-select"
                    aria-label={tr.voiceInput.inputTitle}
                    value={micValue}
                    onChange={(event) => {
                        const value = (event.target as HTMLSelectElement).value;
                        if (mic.inApp) mic.pickApp(value);
                        else mic.pickHere(value);
                    }}
                >
                    <option value="">{t.outputSystem}</option>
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
                <button type="button" class="k-btn k-btn-sm oa-sound-btn" onClick={() => (on ? stop() : void start())}>
                    {on ? t.stop : t.check}
                </button>
            </div>
            <span class="oa-mic-bar" role="meter" aria-label={t.level} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
                <i style={{ transform: `translateX(${percent - 100}%)` }} />
            </span>
            <div class="oa-sound-row">
                <span class="oa-sound-glyph">
                    <SpeakerGlyph />
                </span>
                {output.options.length > 0 ? (
                    <select
                        class="oc-mic-select oa-sound-select"
                        aria-label={t.output}
                        value={output.value}
                        onChange={(event) => {
                            setChimed(false);
                            output.pick((event.target as HTMLSelectElement).value);
                        }}
                    >
                        <option value="">{t.outputSystem}</option>
                        {output.options.map((device) => (
                            <option key={device.id} value={device.id}>
                                {device.label}
                            </option>
                        ))}
                    </select>
                ) : (
                    <span class="small oa-sound-system">{t.outputSystem}</span>
                )}
                <button type="button" class="k-btn k-btn-sm oa-sound-btn" onClick={listen}>
                    {t.listen}
                </button>
            </div>
            <p class="small oa-sound-status" role="status">
                {status}
            </p>
            {wrong && (
                <MicProblem>
                    <p class="small onb-problem" role="alert">
                        {wrong}
                    </p>
                </MicProblem>
            )}
        </Card>
    );
}

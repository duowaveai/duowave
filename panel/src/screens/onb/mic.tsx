// Первые шаги компьютера → «Микрофон» (docs/plans/onboarding-computer.md, часть B): одно разрешение — микрофон, и
// полоска уровня, как в «Настройках» → «Микрофон». Про локальную сеть здесь ни слова: её спросят в «Добавить
// устройство», когда понадобится.

import { useEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { Recorder, recordingSupport } from '../../recorder';
import { PermissionRows, actionable, usePermissions } from '../../ui/permissions';
import { startRecorder } from '../../voice/mic';
import { MicPicker } from '../voice-input';
import { useStepNav } from './nav';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-computer.css';

/** Сколько слушает проверка. */
const CHECK_MS = 8_000;
/** Микрофон разрешён: у устройств теперь есть названия (voice-input.tsx слушает это событие). */
const MIC_ALLOWED = 'duowave:mic-allowed';

export function MicStep() {
    const t = tr.onbComputer.mic;
    const perms = usePermissions(true);
    const inApp = !!perms.view && actionable(perms.view);
    const [level, setLevel] = useState<number | null>(null);
    const [heard, setHeard] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const recorder = useRef<Recorder | null>(null);
    const timer = useRef(0);
    useStepNav({}, []);
    const stop = () => {
        window.clearTimeout(timer.current);
        recorder.current?.cancel();
        recorder.current = null;
        setLevel(null);
    };
    useEffect(() => stop, []);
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
    const on = level !== null;
    const percent = Math.round((level ?? 0) * 100);
    return (
        <div class="onb-split">
            <section class="onb-col oc-col">
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{t.lead}</p>
                {inApp && <PermissionRows perms={perms} items={['microphone']} look="onb" />}
                <div class="card card-tight oc-mic">
                    <div class="oc-mic-row">
                        <span class="oc-mic-text" role="status">
                            {heard ? t.heard : on ? t.listening : t.idle}
                        </span>
                        <button type="button" class="dw-btn dw-btn-sm dw-btn-dark" onClick={() => (on ? stop() : void start())}>
                            {on ? t.stop : t.check}
                        </button>
                    </div>
                    <span class="bar oc-mic-bar" role="meter" aria-label={t.level} aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
                        <i style={{ transform: `translateX(${percent - 100}%)` }} />
                    </span>
                    {/* Как в системе — сразу; другой микрофон выбирают здесь же (владелец, 28.11). Смена — проверка с начала. */}
                    <MicPicker look="onb" onPick={stop} />
                </div>
                {problem && (
                    <p class="small onb-problem" role="alert">
                        {problem}
                    </p>
                )}
                <p class="small oc-note">{t.networkLater}</p>
            </section>
        </div>
    );
}

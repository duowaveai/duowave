// Первые шаги компьютера → «Первая фраза» (docs/plans/onboarding-computer.md, часть G): настоящий разговор — клавиша
// человека или «Сказать», ответ голосом, — и под ним три строки из журнала этого запроса: что услышал, о чём подумал,
// что сказал, у каждой время и где это было. Над строками — быстрый выбор варианта (screens/variants.tsx): сменил,
// сказал ещё раз, сравнил. Голоса языка — в одно нажатие: голос ставится и повторяет последний ответ.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, type Place, type RequestStep, type RequestView } from '../../api';
import { tr } from '../../i18n';
import { usePoll } from '../../poll';
import { micOn, onMic, toggleListening } from '../../voice/mic';
import { sayAloud } from '../../voice/speak';
import { KeyPicker } from './key-picker';
import { VariantChoice, VoiceChips, useVariants } from '../variants';
import { useOnboarding, useStepNav } from './nav';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-computer.css';

/** Журнал читается так часто, пока человек на шаге: ответ виден сразу после разговора. */
const TRACE_MS = 1_500;

/** Шаг пути вопроса по фазе. */
function stepOf(request: RequestView, phase: RequestStep['phase']): RequestStep | undefined {
    return request.steps.find((step) => step.phase === phase);
}

/** Где сделан шаг: на этом компьютере или через интернет. */
function placeWords(by: Place | undefined): string | null {
    const t = tr.variants.side;
    if (by === 'own') return t.here;
    if (by === 'cloud' || by === 'agent') return t.cloud;
    return null;
}

/** Одна строка разговора: что, чем, сколько и где. */
function TraceLine({ label, text, step }: { label: string; text?: string; step?: RequestStep }) {
    const t = tr.onbComputer.hello;
    const where = placeWords(step?.by);
    return (
        <li class="oc-trace-line">
            <span class="oc-trace-label">{label}</span>
            <span class="oc-trace-body">
                {text && <span class="oc-trace-text">«{text}»</span>}
                {step?.what && <span class="small oc-trace-what">{step.what}</span>}
            </span>
            <span class="oc-trace-end">
                {step?.ms != null && <span class="small">{t.seconds(step.ms)}</span>}
                {where && <span class={`vr-side vr-side-${step?.by === 'own' ? 'here' : 'cloud'}`}>{where}</span>}
            </span>
        </li>
    );
}

/** Последний запрос с тех пор, как шаг открыли: ход этого разговора. */
function useLastTrip(): RequestView | null {
    const [since] = useState(() => Date.now());
    const [trip, setTrip] = useState<RequestView | null>(null);
    usePoll({
        every: TRACE_MS,
        read: (signal) =>
            api
                .requests({ limit: 3 })
                .then(({ requests }) => {
                    if (signal.aborted) return;
                    const fresh = requests.find((request) => Date.parse(request.startedAt) >= since - 1000);
                    if (fresh) setTrip(fresh);
                })
                .catch(() => undefined),
    });
    return trip;
}

export function HelloStep() {
    const t = tr.onbComputer.hello;
    const onboarding = useOnboarding();
    const variants = useVariants();
    const trip = useLastTrip();
    const [listening, setListening] = useState(micOn());
    useEffect(() => onMic(setListening), []);
    useStepNav({}, []);
    const voices = useRef<HTMLDivElement>(null);
    const view = variants.view;
    const allReady = !!view && view.hearing.state === 'ready' && view.thinking.state === 'ready' && view.voice.state === 'ready';
    const speak = stepOf(trip ?? ({ steps: [] } as unknown as RequestView), 'speak');
    const answered = !!trip && (trip.status === 'answered' || !!trip.answer);
    return (
        <div class="oc-hello">
            <section class="oc-hello-head">
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{t.lead}</p>
                <KeyPicker>
                    <span class="small">{t.or}</span>
                    <button type="button" class={`dw-btn dw-btn-lg ${listening ? 'dw-btn-dark' : 'dw-btn-accent'}`} aria-pressed={listening} onClick={() => toggleListening()}>
                        {listening ? t.listening : t.say}
                    </button>
                </KeyPicker>
            </section>

            <section class="card card-tight oc-trace" aria-live="polite">
                {trip ? (
                    <ul class="oc-trace-lines">
                        <TraceLine label={t.heard} text={trip.text} step={stepOf(trip, 'recognize')} />
                        <TraceLine label={t.thought} step={stepOf(trip, 'think')} />
                        <TraceLine label={t.said} text={trip.answer} step={speak} />
                    </ul>
                ) : (
                    <p class="small oc-trace-wait">{t.waiting}</p>
                )}
                {trip?.error && (
                    <p class="small onb-problem" role="alert">
                        {trip.error}
                    </p>
                )}
                {answered && <p class="small oc-trace-note">{speak ? (allReady ? t.allGood : t.notReady) : t.textOnly}</p>}
            </section>

            {view && (
                <>
                    <VariantChoice
                        view={view}
                        onView={variants.set}
                        reread={variants.reread}
                        onThinking={() => onboarding.goTo?.('ai')}
                        onFix={(fix) => {
                            if (fix === 'voice') voices.current?.scrollIntoView({ behavior: 'smooth', block: 'center' });
                        }}
                    />
                    <div ref={voices}>
                        <VoiceChips
                            view={view}
                            onChanged={variants.reread}
                            onPicked={() => {
                                // Новый голос повторяет последний ответ: сравнить на слух.
                                if (trip?.answer) void sayAloud(trip.answer);
                            }}
                        />
                        {answered && <p class="small oc-note">{t.repeat}</p>}
                    </div>
                </>
            )}
        </div>
    );
}

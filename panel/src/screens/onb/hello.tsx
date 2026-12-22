// Step 4 «Первая фраза» (docs/plans/simpler-hub.md, decision 36), on every branch. At the left a real talk: the
// person's key or «Сказать», the answer out loud, and under it three lines from the log of this request (what was
// heard, what was thought, what was said), each with its time and where it ran. Then one quiet line with the voice of
// the answers. At the right «Попробуйте сами» (try.tsx): a show of what one can say, nothing done for real.
// The choice of where hearing, thinking and voice run is on step 3 now.

import { useEffect, useState } from 'preact/hooks';

import { api, type Place, type RequestStep, type RequestView } from '../../api';
import { tr } from '../../i18n';
import { KMic } from '../../kit/icons';
import { Button, Card, Chip, Kbd } from '../../kit/parts';
import { usePoll } from '../../poll';
import { micOn, onMic, toggleListening } from '../../voice/mic';
import { keyLabel, useTalkKeyChoice } from '../../voice/talk-key';
import { useVariants } from '../variants';
import { useOnboarding, useStepNav } from './nav';
import { pendingOf } from './trip';
import { TryStep } from './try';
import '../../ui/onb-first.css';

/** The log is read this often while the step is open: the answer shows right after the talk. */
const TRACE_MS = 1_500;

/** The step of the request's way by its phase. */
function stepOf(request: RequestView, phase: RequestStep['phase']): RequestStep | undefined {
    return request.steps.find((step) => step.phase === phase);
}

/** Where a step ran: on this computer or through the internet. */
function placeOf(by: Place | undefined): 'here' | 'cloud' | null {
    if (by === 'own') return 'here';
    if (by === 'cloud' || by === 'agent') return 'cloud';
    return null;
}

/** The read while a talk goes on: the answer's steps show as they come. */
const TRACE_LIVE_MS = 400;

/** One line of the talk: what, by what, how long and where; the line under way shows a spinner and what goes on. */
function TraceLine({ label, text, step, pending }: { label: string; text?: string; step?: RequestStep; pending?: string }) {
    const t = tr.onbComputer.hello;
    const where = placeOf(step?.by);
    return (
        <li class={`of-line${pending ? ' is-pending' : ''}`} aria-busy={pending ? true : undefined}>
            <span class="of-line-top">
                <span class="of-label">{label}</span>
                {pending && <span class="k-spinner of-spin" aria-hidden="true" />}
                {!pending && step?.ms != null && <span class="of-ms">{t.seconds(step.ms)}</span>}
                {where && <Chip tone={where === 'here' ? 'ok' : 'outline'}>{tr.variants.side[where]}</Chip>}
            </span>
            {text && <span class="of-text">«{text}»</span>}
            {pending && <span class="of-what">{pending}</span>}
            {!pending && step?.what && <span class="of-what">{step.what}</span>}
        </li>
    );
}

/** The last request since the step was opened: the way of this talk. */
function useLastTrip(listening: boolean): RequestView | null {
    const [since] = useState(() => Date.now());
    const [trip, setTrip] = useState<RequestView | null>(null);
    // Read often while the person talks or the answer is on its way, so each step shows when it comes.
    const live = listening || trip?.status === 'active';
    usePoll({
        every: live ? TRACE_LIVE_MS : TRACE_MS,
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
    const key = useTalkKeyChoice();
    const [listening, setListening] = useState(micOn());
    useEffect(() => onMic(setListening), []);
    const trip = useLastTrip(listening);
    const pending = pendingOf(trip, listening);
    // A new talk starts with empty lines: the last one's answer does not stay under «Слушаю…».
    const shown = pending === 'listen' ? null : trip;
    useStepNav({}, []);
    const view = variants.view;
    const allReady = !!view && view.hearing.state === 'ready' && view.thinking.state === 'ready' && view.voice.state === 'ready';
    const speak = trip ? stepOf(trip, 'speak') : undefined;
    const answered = !!trip && (trip.status === 'answered' || !!trip.answer);
    const voiced = !!view && view.voice.side !== 'none' && view.voice.state !== 'missing';
    return (
        <div class="of">
            <section class="of-talk" aria-labelledby="of-title">
                <h1 id="of-title" class="h2">
                    {t.title}
                </h1>
                <p class="lead">{t.lead}</p>
                <div class="of-say">
                    <Button kind={listening ? 'dark' : 'accent'} icon={<KMic />} aria-pressed={listening} onClick={() => toggleListening()} class={listening ? 'of-live' : undefined}>
                        {listening ? t.listening : t.say}
                    </Button>
                    <span class="of-or">{t.or}</span>
                    <Kbd>{keyLabel(key)}</Kbd>
                </div>

                <Card class="of-trace">
                    <div aria-live="polite">
                        {shown || pending ? (
                            <ul class="of-lines">
                                <TraceLine
                                    label={t.heard}
                                    text={shown?.text}
                                    step={shown ? stepOf(shown, 'recognize') : undefined}
                                    pending={pending === 'listen' ? t.listening : pending === 'heard' ? t.pendingHeard : undefined}
                                />
                                <TraceLine label={t.thought} step={shown ? stepOf(shown, 'think') : undefined} pending={pending === 'thought' ? t.pendingThought : undefined} />
                                <TraceLine label={t.said} text={shown?.answer} step={shown ? speak : undefined} pending={pending === 'said' ? t.pendingSaid : undefined} />
                            </ul>
                        ) : (
                            <p class="of-wait">{t.waiting}</p>
                        )}
                        {shown?.error && (
                            <p class="onb-problem of-problem" role="alert">
                                {shown.error}
                            </p>
                        )}
                        {answered && <p class="of-note">{speak ? (allReady ? t.allGood : t.notReady) : t.textOnly}</p>}
                    </div>
                </Card>

                {view && (
                    <p class="of-voice">
                        <span>{voiced ? t.voice(view.voice.title) : t.voiceNone}</span>
                        {onboarding.goTo && (
                            <Button kind="ghost" size="sm" onClick={() => onboarding.goTo?.('mind')}>
                                {t.voiceChange}
                            </Button>
                        )}
                    </p>
                )}
            </section>

            <TryStep />
        </div>
    );
}

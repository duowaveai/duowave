// The dictation pill (docs/plans/dictation.md, Д7): the DuoWave app's own small window over every window, opened at
// `#/dictation-pill`. Like the strip (screens/voice-strip.tsx) it is see-through and never takes the focus, so the
// person keeps typing where they are; unlike it, it only shows a dictation. The page paints nothing but a dark pill,
// 336 × 48 CSS px, 4 px under the window's top edge and in its middle: a window 360 × 64 holds it with its
// shadow (the app's, desktop/src-tauri/src/pill.rs).
//
// It reads only the stream of the dictation (`GET /api/v1/dictation/events`, voice/dictation.ts) and never inserts
// anything: «Включаю микрофон…» until the microphone's first sound (a Bluetooth headset takes a moment), «+1» for each
// dictation before this one still being recognised, «Ещё раз» for one that was not, «Слушаю…» with a wave of the voice
// and the words running by as they are recognised, hands-free a timer and the stop button, the timer in amber with the
// seconds left when the ceiling is near, «Думаю…» (the words, once there are some), then one line of how it ended. The
// gateway shows and hides the window (2 s after a result, 4 s after a problem, 10 s with a button: «Ещё раз», or
// «Разрешить» where macOS let nothing be typed); the page goes clear by itself after the same time, so a window shown
// again for the next dictation never flashes the old line.

import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { api } from '../api';
import { tr } from '../i18n';
import { endingLine, macHere, useDictationEvents } from './dictation';
import { OPENING_SAID_MS, PILL_IDLE, type PillState, type Wave, clockOf, endingKind, mayAllow, pillAt, pillNext, runMs, runOf, waveBars } from './dictation-model';
import '../ui/dictation-pill.css';

/** The marks of an ending: a tick (in the field), the clipboard, «!» (nothing went in), a cross (dropped). */
const MARKS: Record<ReturnType<typeof endingKind>, string> = {
    inserted: 'M5 12.5l4.5 4.5L19 7.5',
    clipboard: 'M8 5h8v3H8zM6 7H5v13h14V7h-1M9 13h6M9 16h4',
    problem: 'M12 6v8M12 17.5v.5',
    quiet: 'M7 7l10 10M17 7L7 17',
};

function Mark({ kind }: { kind: ReturnType<typeof endingKind> }) {
    return (
        <span class={`dpill-mark is-${kind}`} aria-hidden="true">
            <svg
                width="14"
                height="14"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                stroke-width="2.4"
                stroke-linecap="round"
                stroke-linejoin="round"
            >
                <path d={MARKS[kind]} />
            </svg>
        </span>
    );
}

function Bars({ wave, off }: { wave: Wave; off?: boolean }) {
    return (
        <span class="dpill-bars" aria-hidden="true">
            {waveBars(wave).map((height, at) => (
                <i key={at} class={off ? 'is-off' : undefined} style={{ transform: `scaleY(${height})` }} />
            ))}
        </span>
    );
}

/** Hebrew, Arabic, Urdu: the line begins at the right and runs the other way. */
const RIGHT_TO_LEFT = /[\u0590-\u08ff]/;

/**
 * The recognised words as a running line: what does not fit has gone out at the line's beginning, new words run in
 * from its end. Every place here is measured from the side where the line begins.
 */
function Running({ text }: { text: string }) {
    const box = useRef<HTMLSpanElement>(null);
    const line = useRef<HTMLSpanElement>(null);
    const fresh = useRef<HTMLSpanElement>(null);
    const run = useRef({ text: '', stood: '', fresh: '' });
    /** The line as it was laid out last: its words, its width and the room for it. */
    const laid = useRef({ text: '', width: 0, room: 0 });
    const running = useRef<Animation | null>(null);
    if (run.current.text !== text) run.current = { text, ...runOf(run.current.text, text) };
    const back = RIGHT_TO_LEFT.test(text);

    // After every drawing: the timer or «+1» beside the line takes some of its room.
    useLayoutEffect(() => {
        if (!box.current || !line.current || !fresh.current) return;
        const was = laid.current;
        const now = { text, width: line.current.offsetWidth, room: box.current.clientWidth };
        if (was.text === now.text && was.room === now.room) return;
        laid.current = now;
        const side = back ? 1 : -1;
        const over = Math.max(0, now.width - now.room);
        // How far it has run by this moment, perhaps still on its way.
        const gone = new DOMMatrix(getComputedStyle(line.current).transform).m41 * side;
        const stood = back ? now.width - fresh.current.offsetLeft - fresh.current.offsetWidth : fresh.current.offsetLeft;
        // The words that stood stay where they were, though the line's beginning was cut off.
        const from = was.text && was.text !== now.text ? gone + stood - was.width : gone;
        const at = (px: number): string => `translateX(${px * side}px)`;
        running.current?.cancel();
        line.current.style.transform = at(over);
        box.current.classList.toggle('is-over', over > 0);
        if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
        if (Math.abs(over - from) > 1) {
            running.current = line.current.animate([{ transform: at(from) }, { transform: at(over) }], { duration: runMs(Math.abs(over - from)), easing: 'cubic-bezier(0.3, 0.3, 0.6, 1)' });
        }
        if (was.text !== now.text) fresh.current.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 250 });
    });

    return (
        <span class="dpill-text is-running" dir={back ? 'rtl' : 'ltr'} ref={box}>
            <span class="dpill-line" ref={line}>
                <span>{run.current.stood}</span>
                <span ref={fresh}>{run.current.fresh}</span>
            </span>
        </span>
    );
}

const stop = (cancel: boolean): void => void api.finishDictation(cancel).catch(() => undefined);

/** The kept sound recognised once more: its text goes to the clipboard, the stream says the rest. */
const again = (id: string): void => void api.recognizeKeptDictation(id).catch(() => undefined);

/** The system's question and its list, with the window that shows the switch; the pill makes room for them. */
const allow = (away: () => void): void => {
    away();
    void api.trustDictation(true).catch(() => undefined);
};

export function DictationPillPage() {
    const t = tr.dictation;
    const [state, setState] = useState<PillState>(PILL_IDLE);
    const [now, setNow] = useState(Date.now());
    // Events seen: an answer about the gateway's state counts only if nothing came while it was asked.
    const seen = useRef(0);
    const mac = macHere();

    useDictationEvents(
        (event) => {
            seen.current++;
            const at = Date.now();
            setNow(at);
            setState((was) => pillNext(pillAt(was, at), event, at, mac));
        },
        true,
        // The stream (re)opened: a dictation that ended while it was down is not shown as going on.
        () => {
            const asked = seen.current;
            void api.dictation().then(
                (view) => {
                    if (view.dictating || seen.current !== asked) return;
                    setState((was) => (was.phase === 'opening' || was.phase === 'listening' || was.phase === 'finishing' ? PILL_IDLE : was));
                },
                () => undefined,
            );
        },
    );

    // The timer and the last line's time: four times a second while anything is shown.
    useEffect(() => {
        if (state.phase === 'idle') return;
        const timer = window.setInterval(() => {
            const at = Date.now();
            setNow(at);
            setState((was) => pillAt(was, at));
        }, 250);
        return () => window.clearInterval(timer);
    }, [state.phase]);

    const shown = pillAt(state, now);
    if (shown.phase === 'idle') return <div class="dpill-root" />;

    // The dictations before this one, still being recognised.
    const queue = shown.queue > 0 && (
        <span class="dpill-queue" title={t.pillQueue(shown.queue)} aria-label={t.pillQueue(shown.queue)}>
            +{shown.queue}
        </span>
    );
    const note = shown.note && shown.noteUntil > now ? endingLine(shown.note, mac) : null;

    let body: preact.ComponentChildren;
    if (shown.phase === 'opening') {
        body = (
            <>
                <Bars wave={shown.wave} off />
                <span class="dpill-text is-hint">{now - shown.since >= OPENING_SAID_MS ? t.pillOpening : ''}</span>
                {queue}
            </>
        );
    } else if (shown.phase === 'listening') {
        const left = shown.soonUntil > now ? Math.ceil((shown.soonUntil - now) / 1000) : 0;
        const timer = shown.handsFree || left > 0;
        const hint = shown.fellBack ? t.pillFellBack : t.listening;
        body = (
            <>
                <Bars wave={shown.wave} />
                {shown.text && !note ? <Running text={shown.text} /> : <span class="dpill-text is-hint">{note ?? hint}</span>}
                {queue}
                {timer && (
                    <span class={`dpill-time${left > 0 ? ' is-soon' : ''}`} aria-label={left > 0 ? t.pillLeft(left) : undefined}>
                        {left > 0 ? clockOf(left * 1000) : clockOf(now - shown.since)}
                    </span>
                )}
                {shown.handsFree && (
                    <>
                        <button type="button" class="dpill-stop" aria-label={t.pillStop} title={t.pillStop} onClick={() => stop(false)}>
                            <span />
                        </button>
                        <button type="button" class="dpill-x" aria-label={t.pillCancel} title={t.pillCancel} onClick={() => stop(true)}>
                            <svg
                                width="12"
                                height="12"
                                viewBox="0 0 24 24"
                                fill="none"
                                stroke="currentColor"
                                stroke-width="2.6"
                                stroke-linecap="round"
                                aria-hidden="true"
                            >
                                <path d="M6 6l12 12M18 6L6 18" />
                            </svg>
                        </button>
                    </>
                )}
            </>
        );
    } else if (shown.phase === 'finishing') {
        body = (
            <>
                <span class="dpill-dots" aria-hidden="true">
                    <i />
                    <i />
                    <i />
                </span>
                {shown.text && !note ? (
                    <Running text={shown.text} />
                ) : (
                    <span class="dpill-text" role="status">
                        {note ?? t.thinking}
                    </span>
                )}
                {queue}
            </>
        );
    } else if (shown.phase === 'tried') {
        body = (
            <>
                <Mark kind="inserted" />
                <span class="dpill-text" role="status">
                    {t.pillTried}
                </span>
            </>
        );
    } else {
        const ending = shown.ending ?? 'failed';
        body = (
            <>
                <Mark kind={endingKind(ending)} />
                <span class="dpill-text" role="status">
                    {endingLine(ending, mac)}
                </span>
                {shown.kept && (
                    <button type="button" class="dpill-again" onClick={() => again(shown.kept ?? '')}>
                        {t.pillAgain}
                    </button>
                )}
                {mayAllow(ending, mac) && (
                    <button type="button" class="dpill-again" onClick={() => allow(() => setState(PILL_IDLE))}>
                        {t.trustAsk}
                    </button>
                )}
            </>
        );
    }

    return (
        <div class="dpill-root">
            <div class={`dpill is-${shown.phase}`} role="group" aria-label={t.pillLabel}>
                {body}
            </div>
        </div>
    );
}

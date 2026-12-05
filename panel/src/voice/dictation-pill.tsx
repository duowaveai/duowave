// The dictation pill (docs/plans/dictation.md, Д7): the DuoWave app's own small window over every window, opened at
// `#/dictation-pill`. Like the strip (screens/voice-strip.tsx) it is see-through and never takes the focus, so the
// person keeps typing where they are; unlike it, it only shows a dictation. The page paints nothing but a dark pill,
// 300 × 48 CSS px, 4 px under the window's top edge and in its middle: any window at least 320 × 64 holds it with its
// shadow (the app's is 360 × 64, desktop/src-tauri/src/pill.rs).
//
// It reads only the stream of the dictation (`GET /api/v1/dictation/events`, voice/dictation.ts) and never inserts
// anything: «Слушаю…» with the level and the last words, hands-free a timer and the stop button, the timer in amber
// with the seconds left when the ceiling is near, «Думаю…», then one line of how it ended. The gateway shows and hides
// the window (2 s after a result, 4 s after a problem); the page goes clear by itself after the same time, so a window
// shown again for the next dictation never flashes the old line.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api } from '../api';
import { tr } from '../i18n';
import { endingLine, macHere, useDictationEvents } from './dictation';
import { PILL_IDLE, type PillState, clockOf, endingKind, levelBars, pillAt, pillNext, tailOf } from './dictation-model';
import '../ui/dictation-pill.css';

/** The last words that fit beside the timer and the buttons, and without them. */
const TAIL_HANDS_FREE = 18;
const TAIL_HELD = 34;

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

const stop = (cancel: boolean): void => void api.finishDictation(cancel).catch(() => undefined);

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
            setState((was) => pillNext(pillAt(was, at), event, at));
        },
        true,
        // The stream (re)opened: a dictation that ended while it was down is not shown as going on.
        () => {
            const asked = seen.current;
            void api.dictation().then(
                (view) => {
                    if (view.dictating || seen.current !== asked) return;
                    setState((was) => (was.phase === 'listening' || was.phase === 'finishing' ? PILL_IDLE : was));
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

    let body: preact.ComponentChildren;
    if (shown.phase === 'listening') {
        const left = shown.soonUntil > now ? Math.ceil((shown.soonUntil - now) / 1000) : 0;
        const timer = shown.handsFree || left > 0;
        const hint = shown.fellBack ? t.pillFellBack : t.listening;
        const words = shown.text ? tailOf(shown.text, timer ? TAIL_HANDS_FREE : TAIL_HELD) : hint;
        body = (
            <>
                <span class="dpill-bars" aria-hidden="true">
                    {levelBars(shown.level).map((height, at) => (
                        <i key={at} style={{ transform: `scaleY(${height})` }} />
                    ))}
                </span>
                <span class={`dpill-text${shown.text ? '' : ' is-hint'}`}>{words}</span>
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
                <span class="dpill-text" role="status">
                    {t.thinking}
                </span>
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

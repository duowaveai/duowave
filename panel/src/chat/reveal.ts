// An answer typed out while the chat is open, the way chat agents do it (the Vercel AI SDK's `smoothStream`, ChatGPT,
// Claude.ai): the words wait in a buffer and come out at a steady pace, by whole words, not in the jumps the network
// gives. The pace grows with what is left: a short answer types for a moment, a long block that came whole (we waited
// for it) ends in at most `CAP_MS`. Each time more text comes the pace is set again, so a stream comes out evenly.
// Old lines are never typed: only an answer that arrives while the chat is open (markdown-view.tsx `Words`). No DOM
// here: scripts/panel-check.ts reads it with node.

/** Characters a second when little is left: a short answer is read as it types. */
export const BASE_CPS = 90;
/** The longest a reveal of what is in the buffer takes. */
export const CAP_MS = 1_200;

export interface Reveal {
    /** Where the reveal is, in characters (a fraction too); `shownOf` gives what is drawn. */
    shown: number;
    /** When the last step was taken. */
    at: number;
    /** When what is in the buffer will be all shown. */
    until: number;
    /** The length the pace was set for. */
    target: number;
}

/** A reveal that starts at `shown` characters. */
export const revealFrom = (shown: number, now: number): Reveal => ({ shown, at: now, until: now, target: shown });

/** More text came (or the text was replaced): the pace is set for what is left now. */
export function retarget(state: Reveal, length: number, now: number): Reveal {
    const shown = Math.min(state.shown, length);
    const left = length - shown;
    return { shown, at: now, until: now + Math.min((left / BASE_CPS) * 1000, CAP_MS), target: length };
}

/** One step at `now`: the share of what is left that its time asks for. The place is exact; `shownOf` cuts it. */
export function step(state: Reveal, text: string, now: number): Reveal {
    const length = text.length;
    if (state.target !== length) state = retarget(state, length, now);
    const left = length - state.shown;
    if (left <= 0) return { ...state, shown: length, at: now };
    const share = now >= state.until ? 1 : Math.min(1, (now - state.at) / (state.until - state.at));
    return { ...state, shown: Math.min(length, state.shown + left * share), at: now };
}

/** What is shown of `text`: up to the end of the last whole word reached (with the spaces after it), so a word never shows half. */
export function shownOf(state: Reveal, text: string): number {
    if (state.shown >= text.length) return text.length;
    const reached = text.slice(0, Math.floor(state.shown));
    const cut = reached.search(/\S*$/);
    return cut;
}

/** The reveal is done. */
export const revealed = (state: Reveal, text: string): boolean => state.shown >= text.length;

// ─── Handing over from the streamed answer to its line ───────

/** What the streamed answer showed last: its line, written a moment later, goes on from there instead of again. */
let last: { text: string; shown: number; at: number } | null = null;
/** How long after the stream its line may take the hand-over. */
const HANDOVER_MS = 15_000;

/** The streamed answer showed `shown` characters of `text`. */
export function noteShown(text: string, shown: number, now: number): void {
    last = { text, shown, at: now };
}

/** Where a new line's reveal starts: what the streamed answer already showed of the same words, else 0. */
export function startOf(text: string, now: number): number {
    if (!last || now - last.at > HANDOVER_MS) return 0;
    const seen = last.text.slice(0, last.shown);
    let same = 0;
    while (same < seen.length && same < text.length && seen[same] === text[same]) same++;
    // Whole words only: a cut inside a word goes back to its start.
    if (same < text.length && same < seen.length) same = text.slice(0, same).search(/\S*$/);
    return same;
}

/** For the checks: forget the hand-over. */
export function forgetShown(): void {
    last = null;
}

/** A person who asked for less motion sees an answer at once. */
export function reducedMotion(): boolean {
    return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}

// How far an install went, as one number for the page's button, the card and the pill (docs/plans/app-windows.md, stage
// 2). The hub tells no bytes of a package on its way, so the number is worked out from the steps: each step has its share
// of the whole by the time it usually takes, a finished one counts whole, the voice's download counts by its own percent,
// and a step with no number of its own fills slowly and never quite reaches its end. Pure: tested by progress.test.ts.

import type { StepState } from './plan';

/** A step as the count sees it. */
export interface Paced {
    state: StepState;
    /** How long it usually takes, seconds: its share of the whole. */
    seconds: number;
    /** Its own percent, when it has one. */
    percent?: number;
    /** When it began (ms), for a step with no number of its own. */
    since?: number;
}

/** A step without a number is drawn at most this far: only its real end closes it. */
const NEVER_WHOLE = 0.94;

/** What part of a step is done, 0–1. */
function partOf(step: Paced, now: number): number {
    if (step.state === 'wait' || step.state === 'fail') return 0;
    if (step.state !== 'run') return 1;
    if (step.percent !== undefined) return Math.min(Math.max(step.percent, 0), 100) / 100;
    const gone = Math.max(0, now - (step.since ?? now)) / 1000;
    return NEVER_WHOLE * (1 - Math.exp(-gone / Math.max(step.seconds, 0.5)));
}

/**
 * The whole install in percent, a whole number: 0–99 while it goes, 100 only when every step ended. `before` is what was
 * shown last: the number never goes back, neither on a retry nor when a download starts anew.
 */
export function percentOf(steps: Paced[], now: number, before = 0): number {
    if (steps.length === 0) return before;
    if (steps.every((step) => step.state !== 'wait' && step.state !== 'run' && step.state !== 'fail')) return 100;
    const whole = steps.reduce((sum, step) => sum + step.seconds, 0);
    const done = steps.reduce((sum, step) => sum + step.seconds * partOf(step, now), 0);
    return Math.max(before, Math.min(99, Math.floor((done / Math.max(whole, 0.001)) * 100)));
}

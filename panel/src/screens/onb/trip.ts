// Which line of «Первая фраза» (onb/hello.tsx) goes on now: plain logic, checked by panel-check.

import type { RequestStep, RequestView } from '../../api';

/** The line of the talk under way: the first of hearing, thinking and saying not done yet; null — none goes on. */
export type Pending = 'listen' | 'heard' | 'thought' | 'said';
export function pendingOf(trip: Pick<RequestView, 'status' | 'steps' | 'text' | 'answer'> | null, listening: boolean): Pending | null {
    if (listening && (!trip || trip.status !== 'active')) return 'listen';
    if (!trip || trip.status !== 'active') return null;
    const done = (phase: RequestStep['phase']) => trip.steps.some((step) => step.phase === phase && step.ms != null);
    if (!done('recognize') && !trip.text) return 'heard';
    if (!done('think') && !trip.answer) return 'thought';
    if (!done('speak')) return 'said';
    return null;
}

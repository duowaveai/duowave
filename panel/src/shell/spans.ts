// How long a work goes and what a run by the clock came to, in words, and the clock such words follow.

import { useEffect, useState } from 'preact/hooks';

import type { ClockRun } from '../api';
import { formatDate, tr } from '../i18n';
import { seconds } from '../screens/trip';

/** «2 мин», «1 ч 5 мин»: how long a work runs, to the minute. */
export function ranFor(ms: number): string {
    const minutes = Math.floor(Math.max(0, ms) / 60_000);
    if (minutes < 1) return tr.face.ranSeconds;
    if (minutes < 60) return tr.face.ranMinutes(minutes);
    return tr.face.ranHours(Math.floor(minutes / 60), minutes % 60);
}

/** «12 с», «2 мин»: how long a step took; one under a minute, in seconds. */
export const tookFor = (ms: number): string => (ms < 60_000 ? seconds(ms) : ranFor(ms));

/** A moment by this browser's clock: today «14:05», earlier «15 нояб., 14:05». `skew`: the gateway's clock against it. */
export function whenOf(at: number, skew = 0): string {
    const ours = at - skew;
    const today = new Date(ours).toDateString() === new Date().toDateString();
    return formatDate(ours, { ...(today ? {} : { day: 'numeric', month: 'short' }), hour: '2-digit', minute: '2-digit' });
}

/** What a schedule's run came to, for a person. null: an agent took it, and its task speaks for itself. */
export function runWords(run: ClockRun): string | null {
    if (run.how === 'task') return null;
    if (run.how === 'nothing') return run.words ? tr.tasks.timedNothingWhy(run.words) : tr.tasks.timedNothing;
    return run.words ?? null;
}

/** A clock that ticks every ten seconds while `on`: the minutes of a running work, without a request. */
export function useSlowTick(on: boolean): number {
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        if (!on) return;
        setNow(Date.now());
        const timer = window.setInterval(() => setNow(Date.now()), 10_000);
        return () => window.clearInterval(timer);
    }, [on]);
    return now;
}

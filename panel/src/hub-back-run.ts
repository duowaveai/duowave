// The hub on its way back from a speaker to this computer, in the speaker's panel (`?via=`). The computer is asked itself,
// past the pass: the speaker restarts in the middle of the move. One run for the whole page, so a closed window does not
// lose it; when the hub is at the computer again, the page goes to the computer's own panel, the mirror of the way it came
// here (app.tsx). What the answers mean: hub-back.ts.

import { useEffect, useState } from 'preact/hooks';

import { ApiError, ownApi, problemOf } from './api';
import type { Health, MoveJob, PlacementView, api } from './api';
import { type BackAnswer, type BackPlace, type BackRun, backPlace, backStops, goesOn, heard, homeStays, lookedAt } from './hub-back';
import { tr } from './i18n';
import { VIA_SPEAKER } from './via';

/** What a move is started with. */
export type MoveAsk = Parameters<typeof api.startMove>[0];

const LOOK_MS = 1_500;
/** The steps, all done, stay in sight this long before the page goes. */
const SEEN_MS = 1_500;
/** This computer's side is read this often: more often while the way back waits for the speaker. */
const READ_MS = 15_000;
const WAIT_MS = 5_000;

/** This computer's own panel, at the same place. */
export const toOwnPanel = (): void => location.replace(`${location.pathname}${location.hash}`);

/** Whether this computer's home is still at `key`; null while the computer does not answer. */
export async function lookHome(key: string): Promise<boolean | null> {
    try {
        // Without the sign-in: after a move back the computer may know other people.
        const response = await fetch('/health', { headers: { Accept: 'application/json' } });
        return response.ok ? homeStays(((await response.json()) as { message?: Health }).message?.placement, key) : null;
    } catch {
        return null;
    }
}

let run: BackRun | null = null;
let asked: MoveAsk | null = null;
let timer = 0;
const listeners = new Set<() => void>();

function tell(next: BackRun | null): void {
    run = next;
    for (const listener of [...listeners]) listener();
}

const ask = (id: string): Promise<BackAnswer> =>
    ownApi.moveJob(id).then(
        (job) => ({ job }),
        (e) => (e instanceof ApiError ? { refused: e.status, said: problemOf(e) } : null),
    );

async function step(station: string): Promise<void> {
    const before = run;
    if (!before) return;
    const answer = await ask(before.job.id);
    const { run: after, look } = heard(before, answer, Date.now());
    // The moves are kept in the memory of the gateway: one it does not know was cut by its restart.
    const cut = answer && 'refused' in answer && answer.refused !== 404 ? answer.said : tr.placement.backCut;
    const next = look ? lookedAt(after, await lookHome(station), cut) : after;
    if (run !== before) return;
    tell(next);
    if (next.state === 'back') window.setTimeout(toOwnPanel, SEEN_MS);
    else if (next.state !== 'failed') timer = window.setTimeout(() => void step(station), LOOK_MS);
}

/** Follows a move back that has started; `body`: what it was started with, for a new try. */
export function followBack(job: MoveJob, body?: MoveAsk): void {
    if (!VIA_SPEAKER) return;
    const station = VIA_SPEAKER;
    const known = run?.job.id === job.id;
    if (body || !known) asked = body ?? { to: 'pc', station, address: job.address };
    if (known) return;
    window.clearTimeout(timer);
    tell({ job, state: 'going' });
    timer = window.setTimeout(() => void step(station), LOOK_MS);
}

/** «Попробовать снова»: the same move once more. */
export async function backAgain(): Promise<void> {
    if (asked) followBack(await ownApi.startMove(asked), asked);
}

/** A failure that was seen is not told again. */
export function backSeen(): void {
    if (run?.state === 'failed') tell(null);
}

/** Whether a move back goes on: it takes the page away itself. */
export const goesBack = (): boolean => goesOn(run);

export function useBackRun(): BackRun | null {
    const [, rerender] = useState(0);
    useEffect(() => {
        const update = (): void => rerender((n) => n + 1);
        listeners.add(update);
        update();
        return () => void listeners.delete(update);
    }, []);
    return run;
}

/** This computer's side of the speaker: its record, how the speaker answers it, the rights of the person signed in here. */
export interface OwnSide {
    view: PlacementView | null;
    /** The panel's own rights (`can`) are the speaker's answer; these are the computer's. */
    rights: string[];
    /** Where the hub is taken back from, by the computer's record alone; null while it is not read. */
    place: BackPlace | null;
    error: string | null;
    read: () => void;
}

/** Reads this computer's side while `on`; a move back found going there (the page was opened anew) is followed. */
export function useOwnSide(on = true): OwnSide {
    const [side, setSide] = useState<Omit<OwnSide, 'read'>>({ view: null, rights: [], place: null, error: null });
    const [turn, setTurn] = useState(0);
    useEffect(() => {
        if (!on || !VIA_SPEAKER) return;
        const station = VIA_SPEAKER;
        let alive = true;
        let next = 0;
        const read = async (): Promise<void> => {
            let wait = WAIT_MS;
            try {
                const [view, me] = await Promise.all([ownApi.placement(station), ownApi.me()]);
                if (!alive) return;
                if (view.job?.to === 'pc') followBack(view.job);
                setSide({ view, rights: me.permissions, place: backPlace(view, me.permissions), error: null });
                if (!backStops(view)) wait = READ_MS;
            } catch (e) {
                if (!alive) return;
                // Not this person's to see at the computer: its owner's business.
                const refused = e instanceof ApiError && e.status === 403;
                setSide((before) => ({ ...before, place: before.place ?? (refused ? 'noRight' : null), error: problemOf(e) }));
            }
            next = window.setTimeout(() => void read(), wait);
        };
        void read();
        return () => {
            alive = false;
            window.clearTimeout(next);
        };
    }, [on, turn]);
    return { ...side, read: () => setTurn((n) => n + 1) };
}

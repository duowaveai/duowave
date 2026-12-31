// The hub's way back from a speaker to the computer (docs/plans/station-update-low-memory.md, «Found on the way»), without
// DOM: who may take it back and where, and what each answer of the computer makes of a move that goes on. In the middle
// of the move the speaker restarts, at its end the computer's own gateway does, so neither a silence nor a move nobody
// knows any more is a failure by itself. The calls are in hub-back-run.ts; panel-check takes this file as it is.

import type { HomeDevice, HomeDevices, MoveJob, PlacementHealth, PlacementView } from './api';

/** The speaker's own entry for the computer of its pair (crates/duowave-home, `HOME_COMPUTER`), as the home lists it. */
const PAIR = 'turbo:home-computer';

/**
 * Where the hub is taken back from. `here`: this computer moved it, and the person may. `noRight`: this computer, but
 * its owner does it. `elsewhere`: another device is asked for it.
 */
export type BackPlace = 'here' | 'noRight' | 'elsewhere';

/**
 * By what this computer itself says: its record of the speaker and the rights of the person signed in at it. `named`: the
 * home names this computer as the speaker's own, so one linked to it anew is not sent to itself.
 */
export function backPlace(own: Pick<PlacementView, 'station'> | null | undefined, rights: string[], named = false): BackPlace {
    const record = own?.station?.record;
    if (!record || record.placement === 'pc' || !(record.managed || named)) return 'elsewhere';
    return rights.includes('stations.manage') ? 'here' : 'noRight';
}

/** The computer that moved the hub to the speaker: the one that gives it new versions, else the one of its pair. */
export function moverOf(view: HomeDevices | undefined, giver: string | undefined): HomeDevice | undefined {
    const others = (view?.devices ?? []).filter((device) => device.id !== view?.centre);
    return others.find((device) => device.id === giver) ?? others.find((device) => device.id === PAIR);
}

/**
 * Why the hub cannot be taken back now: its settings and people are at the speaker and come from it. `silent`: DuoWave
 * there does not answer; `key`: it answers and refuses this computer. Not looked at yet is neither. An old record may keep
 * the settings at the computer: then the move needs nothing of them (`to_pc`, crates/duowave-pc/src/placement/moves.rs).
 */
export function backStops(own: Pick<PlacementView, 'station'> | null | undefined): 'silent' | 'key' | null {
    const live = own?.station?.live;
    if (!live || own?.station?.record?.settingsHome === 'pc') return null;
    if (live.keyRefused) return 'key';
    return live.checkedAt && !live.reachable ? 'silent' : null;
}

/**
 * Whether the home is still at `key` (a speaker that is the hub, or a hub over the link) for this computer, by its own
 * `/health`; null: the answer says nothing of it.
 */
export function homeStays(placement: PlacementHealth | undefined, key: string): boolean | null {
    if (!placement) return null;
    if (placement.role !== 'pc') return false;
    const placed = placement.stations?.find((entry) => entry.key === key) ?? (placement.station?.key === key ? placement.station : undefined);
    return (!!placed && placed.placement !== 'pc') || placement.centre?.key === key;
}

/** A move back as the window follows it. */
export interface BackRun {
    job: MoveJob;
    /** `quiet`: the computer does not answer now. `back`: the hub is at the computer again, and the window goes there. */
    state: 'going' | 'quiet' | 'back' | 'failed';
    /** When the move was first seen done, ms. */
    doneAt?: number;
}

/** The move goes on, seen or not: nothing else is to be done to the speaker meanwhile. */
export const goesOn = (run: BackRun | null): boolean => !!run && run.state !== 'failed';

/** The speaker's voice went to the computer already: a move that fails after that leaves the hub at the speaker without it. */
export const voiceWent = (run: BackRun): boolean => run.job.steps.some((step) => step.id === 'point' && step.state === 'done');

/** The computer's gateway starts again about a second after a move that took the settings. This long after, it did not. */
const RESTARTS_MS = 8_000;

/** What the computer said of the move: the move, its refusal in its own words, or nothing. */
export type BackAnswer = { job: MoveJob } | { refused: number; said: string } | null;

/** The steps as they ended when the move itself tells no more. */
function ended(job: MoveJob, error?: string): MoveJob {
    const steps = job.steps.map((step) => {
        if (error !== undefined) return step.state === 'running' ? { ...step, state: 'failed' as const } : step;
        return step.state === 'skipped' ? step : { ...step, state: 'done' as const };
    });
    return { ...job, status: error === undefined ? 'done' : 'failed', error, steps };
}

/**
 * The run after an answer. `look`: the move is over or unknown to the computer, which started again meanwhile (its
 * people may be new ones too, so a refused sign-in counts); where its home is decides, `lookedAt`.
 */
export function heard(run: BackRun, answer: BackAnswer, now: number): { run: BackRun; look: boolean } {
    if (answer && 'job' in answer) {
        const { job } = answer;
        if (job.status === 'failed') return { run: { job, state: 'failed' }, look: false };
        const doneAt = job.status === 'done' ? (run.doneAt ?? now) : undefined;
        return { run: { job, state: 'going', doneAt }, look: doneAt !== undefined && now - doneAt >= RESTARTS_MS };
    }
    const unknown = !!answer && [401, 403, 404].includes(answer.refused);
    return { run: { ...run, state: 'quiet' }, look: unknown };
}

/** The run after a look at where the computer's home is (`homeStays`). `cut`: what to say when the move broke off. */
export function lookedAt(run: BackRun, stays: boolean | null, cut: string): BackRun {
    if (stays === null) return { ...run, state: 'quiet' };
    return stays ? { job: ended(run.job, cut), state: 'failed' } : { job: ended(run.job), state: 'back' };
}

/** The last step is reached: a silence of the computer from here on is its restart. */
export const restartsNow = (run: BackRun): boolean => run.job.status === 'done' || run.job.steps.some((step) => step.id === 'stop' && step.state !== 'pending');

// The first steps (docs/plans/onboarding-simple.md): four screens on every branch, the second one by where the hub lives.
// No DOM and no texts: scripts/panel-check.ts reads the order.
//
// - `computer`: the DuoWave app on the hub's own computer. «Агент» second.
// - `speaker`: a hub on a speaker. «Колонка» second: who answers on it and how to call it.
// - `server`: everything else (Docker, DuoWave's cloud, a hub opened from a browser elsewhere). «Вход» second.
//
// «Пока без входа» leaves out what cannot work without a model: the agent and the first phrase. On this computer
// dictation takes their place.

import type { MachineView, PartNow } from '../../api';

export type Branch = 'computer' | 'speaker' | 'server';

export type StepId = 'hi' | 'agent' | 'speaker' | 'entry' | 'dictation' | 'first' | 'done';

/** The steps of a branch, in order; `later`: went on without a sign-in. */
export function stepsOf(branch: Branch, later = false): StepId[] {
    if (branch === 'speaker') return ['hi', 'speaker', 'first', 'done'];
    if (later) return branch === 'computer' ? ['hi', 'dictation', 'done'] : ['hi', 'entry', 'done'];
    return branch === 'computer' ? ['hi', 'agent', 'first', 'done'] : ['hi', 'entry', 'first', 'done'];
}

/**
 * The branch, picked by itself (decision 28): a speaker when the hub's build is a speaker's; this computer when the panel
 * runs in the DuoWave app on the hub's own computer; a server in every other case. `machine` null: an older gateway
 * without `GET /api/v1/machine`, read by what the panel knows.
 */
export function branchOf(machine: MachineView | null, onStation: boolean, appHere: boolean): Branch {
    if (onStation || machine?.kind === 'station') return 'speaker';
    if (appHere && (!machine || machine.app)) return 'computer';
    return 'server';
}

/** Hearing that is not fetched yet because the home's language is still a guess: nothing went wrong, it comes by itself. */
export const waitsForLanguage = (part: PartNow): boolean => part.state === 'missing' && part.fix === 'language';

/** Hearing and voice worth a word: not what this build has none of, nor what waits for the language. */
export const partShown = (part: PartNow): boolean => (part.side !== 'none' || part.state !== 'missing') && !waitsForLanguage(part);

/** The steps of the earlier onboardings, and the step each of them is part of now. */
const FORMER: Record<string, StepId> = {
    where: 'hi',
    ai: 'hi',
    brain: 'hi',
    mind: 'hi',
    tools: 'agent',
    character: 'speaker',
    answer: 'speaker',
    password: 'first',
    allow: 'first',
    access: 'first',
    mic: 'first',
    hello: 'first',
    try: 'first',
    more: 'done',
    store: 'done',
    status: 'done',
};

/** A step of a record, old or new, as a step of this list; unknown — none. */
export function stepNamed(step: string | undefined, steps: StepId[]): StepId | undefined {
    if (!step) return undefined;
    const named = (steps as string[]).includes(step) ? (step as StepId) : FORMER[step];
    // `speaker` was the speaker's own connection on a computer: on a branch without «Колонка» it is the first step.
    return named && steps.includes(named) ? named : named === 'speaker' ? steps[1] : undefined;
}

/**
 * Where a record goes on (stage 6f): a new record at its step; an old one half way through at the first new step that
 * none of its finished steps covers.
 */
export function resumeAt(steps: StepId[], record: { step?: string; done?: string[] } | undefined): StepId {
    if (!record) return steps[0];
    const at = stepNamed(record.step, steps);
    if (at && (steps as string[]).includes(record.step ?? '')) return at;
    const done = new Set((record.done ?? []).map((step) => stepNamed(step, steps)).filter(Boolean));
    // An old record with steps done passed its first screen (the doors): «Привет» counts as done.
    if (done.size > 0) done.add(steps[0]);
    return steps.find((step) => !done.has(step)) ?? steps[steps.length - 1];
}

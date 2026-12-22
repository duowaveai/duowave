// One onboarding (docs/plans/simpler-hub.md, decisions 21–28, stage 6f): five steps and «Готово» on every branch, the
// second step and the content of the others by where the hub lives. No DOM and no texts: scripts/panel-check.ts reads
// the order.
//
// - `computer`: the DuoWave app on the hub's own computer. «Доступы» second, «Агент» after «Мышление и голос».
// - `speaker`: a hub on a speaker. «Колонка» second: who answers on it and how to call it.
// - `server`: everything else (Docker, DuoWave's cloud, a hub opened from a browser elsewhere). «Вход» second.

import type { MachineView } from '../../api';

export type Branch = 'computer' | 'speaker' | 'server';

export type StepId = 'hi' | 'access' | 'speaker' | 'entry' | 'mind' | 'agent' | 'first' | 'more' | 'done';

/** The steps of a branch, in order. */
export function stepsOf(branch: Branch): StepId[] {
    const second: StepId = branch === 'computer' ? 'access' : branch === 'speaker' ? 'speaker' : 'entry';
    // This computer has «Агент» after «Мышление и голос» (owner, 19.12): who does the work, its own step.
    return branch === 'computer' ? ['hi', second, 'mind', 'agent', 'first', 'more', 'done'] : ['hi', second, 'mind', 'first', 'more', 'done'];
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

/** The steps of the onboarding before the simpler hub, and the new step each of them is part of now. */
const FORMER: Record<string, StepId> = {
    password: 'access',
    allow: 'access',
    where: 'hi',
    mic: 'access',
    ai: 'mind',
    brain: 'mind',
    hello: 'first',
    try: 'first',
    character: 'speaker',
    answer: 'speaker',
    speaker: 'speaker',
    agent: 'more',
    tools: 'more',
    store: 'more',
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

// The path of a screen run as its card draws it (docs/plans/screen-path.md; screens/run-path.tsx). No DOM and no words
// here, as in chat/task.ts: the screen says it in the panel's language, and panel-check runs these as they are.

import type { PathStage, PathStep, RunPath, TaskState } from '../api';

/** The colour of the card's mark and bar. */
export type PathTone = 'going' | 'waits' | 'ok' | 'danger' | 'quiet';

export function toneOfPath(state: TaskState): PathTone {
    switch (state) {
        case 'going':
            return 'going';
        case 'asking':
        case 'paused':
            return 'waits';
        case 'done':
            return 'ok';
        case 'failed':
            return 'danger';
        default:
            return 'quiet';
    }
}

/** It is under way: the card is open by itself. */
export const underWay = (state: TaskState): boolean => state === 'going' || state === 'asking' || state === 'paused' || state === 'queued';

/** How long it worked by now, ms. The gateway counted `took` at its moment `asOf`; `heard` is when that came here. */
export const workedBy = (path: Pick<RunPath, 'state' | 'took'>, heard: number, now: number): number => path.took + (path.state === 'going' ? Math.max(0, now - heard) : 0);

/**
 * The path to draw: `line` came with the chat, `whole` was read by the card. The later one says how the run stands; the
 * steps are the whole one's, where the stages are still the same.
 */
export function pathOf(line: RunPath, whole: RunPath | null): RunPath {
    if (!whole || whole.work !== line.work) return line;
    // An ended run's path is written once: the name and the state are the line's, the steps the whole one's.
    if (whole.asOf >= line.asOf) return underWay(line.state) || underWay(whole.state) ? whole : { ...whole, title: line.title, state: line.state };
    return { ...line, stages: line.stages.map((stage, at) => ({ ...stage, steps: whole.stages[at]?.text === stage.text ? whole.stages[at]?.steps : undefined })) };
}

/** The steps shown while the run goes, unless a person opened them all. */
export const TAIL = 3;

export type StageView = 'closed' | 'tail' | 'open';

/**
 * How a stage stands. `asked`: what the person pressed, kept for as long as the card is on the screen. By itself the
 * stage that goes shows its last steps, one that did not come out all of them, and a run without a plan its steps.
 */
export function stageView(path: RunPath, at: number, asked: boolean | undefined): StageView {
    const stage = path.stages[at];
    if (asked === false || stage.count === 0) return 'closed';
    if (asked) return 'open';
    if (underWay(path.state)) return at === currentStage(path) ? 'tail' : 'closed';
    if (path.stages.length === 1) return 'open';
    return stage.state === 'left' ? 'open' : 'closed';
}

/** The stage the run is at: the one that is worked at, else the last one with steps. */
export function currentStage(path: RunPath): number {
    const working = path.stages.findIndex((stage) => stage.state === 'working');
    if (working >= 0) return working;
    return path.stages.reduce((last, stage, at) => (stage.count > 0 ? at : last), 0);
}

/** The steps of a stage as it stands, and how many before them are not shown. A question that waits is in `now` above. */
export function shownSteps(stage: PathStage, view: StageView): { steps: PathStep[]; earlier: number } {
    const all = stage.steps ?? [];
    const steps = view === 'closed' ? [] : all.filter((step) => step.state !== 'waits');
    if (view !== 'tail' || steps.length <= TAIL) return { steps, earlier: 0 };
    return { steps: steps.slice(-TAIL), earlier: stage.count - (all.length - steps.length) - TAIL };
}

/** The pieces of the bar: one per entry of the plan. None without a plan: the bar goes by itself while the run does. */
export const piecesOf = (path: RunPath): PathStage['state'][] => path.stages.filter((stage) => stage.text !== undefined).map((stage) => stage.state);

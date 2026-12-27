// A task as the panel draws it (docs/plans/task-threads.md, sections 1, 2 and 10): where it stands in «Задачи», its state
// as a ring, the groups of the list, and its talk: the steps of its runs between the lines by time, the beginning
// folded. No DOM and no words here, as in chat/lines.ts: the screens turn these shapes into words of the panel's
// language, and panel-check runs them as they are.

import type { ChatLineView, ResultView, TaskCan, TaskRow, TaskRun, TaskState, TaskStep } from '../api';
import type { ColumnItem } from './lines';

// ─── Its address ────────────────────────────────────────────────────────────────────────────

/** A task's place in «Задачи»: `#/tasks/w-<task>`. */
export const taskTab = (task: string): string => `w-${task}`;

/** The task a place of «Задачи» names; none: another place there. */
export const taskOfTab = (tab: string | null | undefined): string | null => (tab?.startsWith('w-') && tab.length > 2 ? tab.slice(2) : null);

/** The place of a thing offered today (screens/offers.tsx): the line of its card and which of its things. */
export const offerTab = (line: number, at: number): string => `o-${line}-${at}`;

export function offerOfTab(tab: string | null | undefined): { line: number; at: number } | null {
    const found = /^o-(\d+)-(\d+)$/.exec(tab ?? '');
    return found ? { line: Number(found[1]), at: Number(found[2]) } : null;
}

/** Whether a page of «Задачи» scrolls its own columns: the list with a task or an offer, the results, the schedule. */
export const scrollsItself = (tab: string | null | undefined): boolean =>
    !tab || tab === 'results' || tab === 'timed' || taskOfTab(tab) !== null || offerOfTab(tab) !== null;

// ─── Its state ──────────────────────────────────────────────────────────────────────────────

/** The ring of a state: how it is drawn, not how it is said. `check`: what it made waits for «Выполнено»; `fresh`: done, and not looked at yet. */
export type RingLook = 'going' | 'paused' | 'asks' | 'failed' | 'check' | 'done' | 'fresh' | 'queued' | 'stopped';

export function ringOf(row: Pick<TaskRow, 'state' | 'fresh' | 'check'>): RingLook {
    switch (row.state) {
        case 'asking':
            return 'asks';
        case 'going':
            return 'going';
        case 'queued':
            return 'queued';
        case 'paused':
            return 'paused';
        case 'failed':
        case 'unfinished':
            return 'failed';
        case 'stopped':
            return 'stopped';
        default:
            return row.check === 'waits' ? 'check' : row.fresh ? 'fresh' : 'done';
    }
}

/** The colour its state's word is said in; none: the text's own. */
export type StateTone = 'ok' | 'warn' | 'danger';

/** The state's word: one that is done says whether it waits for its person's check. */
export const wordOf = (row: Pick<TaskRow, 'state' | 'check'>): TaskState | 'toCheck' | 'checked' =>
    row.state !== 'done' || !row.check ? row.state : row.check === 'waits' ? 'toCheck' : 'checked';

export function toneOfTask(row: Pick<TaskRow, 'state' | 'fresh' | 'check'>): StateTone | null {
    switch (row.state) {
        case 'asking':
            return 'warn';
        case 'failed':
        case 'unfinished':
            return 'danger';
        case 'done':
            return row.fresh || row.check === 'waits' ? 'ok' : null;
        default:
            return null;
    }
}

const OVER: TaskState[] = ['done', 'failed', 'stopped', 'unfinished'];

/** It ended. */
export const isOver = (row: Pick<TaskRow, 'state'>): boolean => OVER.includes(row.state);

/** How long an open task goes, ms: the run that goes now. One that was done yesterday and goes on has just begun. */
export const goingFor = (row: Pick<TaskRow, 'at'>, now: number): number => Math.max(0, now - row.at);

/** How long an ended task took, ms: its runs, without the time between them. */
export const tookInAll = (runs: Pick<TaskRun, 'at' | 'endedAt'>[]): number => runs.reduce((all, run) => all + Math.max(0, (run.endedAt ?? run.at) - run.at), 0);

/** The share of its plan that is done, for the ring: a going task always shows a little. */
export const shareOf = (row: Pick<TaskRow, 'plan'>): number => (row.plan && row.plan.total > 0 ? Math.min(1, row.plan.done / row.plan.total) : 0);

// ─── The list ───────────────────────────────────────────────────────────────────────────────

/** A group of the list: what waits for an answer, for a check, what goes, what ended today, and older days by their date. */
export type TaskGroup = { id: 'waits' | 'check' | 'goes' | 'today'; rows: TaskRow[] } | { id: 'day'; at: number; rows: TaskRow[] };

const dayOf = (at: number): string => new Date(at).toDateString();

/**
 * The rows of the list in their groups, each in the order the gateway gave them. A row stands in its group by its state
 * and does not move in it because the state changed.
 */
export function groupsOf(rows: TaskRow[], now: number): TaskGroup[] {
    const today = dayOf(now);
    const waits = rows.filter((row) => row.state === 'asking');
    const goes = rows.filter((row) => row.state === 'going' || row.state === 'queued' || row.state === 'paused');
    const check = rows.filter((row) => ringOf(row) === 'check');
    const ended = rows.filter((row) => isOver(row) && ringOf(row) !== 'check');
    const groups: TaskGroup[] = [];
    if (waits.length > 0) groups.push({ id: 'waits', rows: waits });
    if (check.length > 0) groups.push({ id: 'check', rows: check });
    if (goes.length > 0) groups.push({ id: 'goes', rows: goes });
    const endedToday = ended.filter((row) => dayOf(row.endedAt ?? row.at) === today);
    if (endedToday.length > 0) groups.push({ id: 'today', rows: endedToday });
    const days = new Map<string, TaskRow[]>();
    for (const row of ended) {
        const day = dayOf(row.endedAt ?? row.at);
        if (day !== today) days.set(day, [...(days.get(day) ?? []), row]);
    }
    for (const list of days.values()) groups.push({ id: 'day', at: list[0].endedAt ?? list[0].at, rows: list });
    return groups;
}

/** What could be done with a task and still can: no other button comes to where one stood. */
const stillCan = (before: TaskCan, now: TaskCan): TaskCan => ({
    pause: before.pause && now.pause,
    resume: before.resume && now.resume,
    stop: before.stop && now.stop,
    again: before.again && now.again,
    check: before.check && now.check,
});

/**
 * The list as it stood (`before`) while the pointer is on its way to something in it: a row keeps its place, its group and
 * its height, gets no new button, and says what is so now; a new one waits. Older ones loaded meanwhile come after all:
 * they move nothing.
 */
export function heldGroups(before: TaskGroup[], now: TaskGroup[]): TaskGroup[] {
    const all = now.flatMap((group) => group.rows);
    const rows = new Map(all.map((row) => [row.id, row]));
    const held = new Set(before.flatMap((group) => group.rows.map((row) => row.id)));
    const asItStood = (row: TaskRow): TaskRow[] => {
        const next = rows.get(row.id);
        return next ? [{ ...next, fresh: row.fresh, results: row.results, can: stillCan(row.can, next.can) }] : [];
    };
    const groups = before.map((group) => ({ ...group, rows: group.rows.flatMap(asItStood) })).filter((group) => group.rows.length > 0);
    const after = new Set(all.slice(Math.max(...all.map((row, at) => (held.has(row.id) ? at + 1 : 0)), 0)));
    for (const group of now) {
        const later = group.rows.filter((row) => after.has(row));
        const last = groups[groups.length - 1];
        const same = last && last.id === group.id && (last.id !== 'day' || group.id !== 'day' || dayOf(last.at) === dayOf(group.at));
        if (same) last.rows.push(...later);
        else if (later.length > 0) groups.push({ ...group, rows: later });
    }
    return groups;
}

// ─── In a chat ──────────────────────────────────────────────────────────────────────────────

/** The tasks whose row stands on this page of a chat: the row says how the task is, so its other lines draw none. */
export const rowsOf = (lines: Pick<ChatLineView, 'card'>[]): Set<string> =>
    new Set(lines.flatMap((line) => (line.card?.kind === 'work' && line.card.row ? [line.card.row.id] : [])));

/**
 * The tasks whose end is news and stands in this chat in words alone: the task by the line that says it. The person looks
 * at it here; what a task made is looked at by opening it (docs/plans/task-threads.md, section 11).
 */
export function endsToRead(lines: Pick<ChatLineView, 'id' | 'who' | 'task' | 'card'>[]): Map<number, string> {
    const fresh = new Set(lines.flatMap(({ card }) => (card?.kind === 'work' && card.row?.fresh && card.row.made === 0 ? [card.row.id] : [])));
    const last = new Map<string, number>();
    for (const line of lines) if (line.who !== 'person' && line.task && fresh.has(line.task)) last.set(line.task, line.id);
    return new Map([...last].map(([task, line]) => [line, task]));
}

/** Parts of an agent's card that only hand a file over: the file's own chip says the same and opens it. */
const HANDS_OVER = ['file', 'say', 'buttons', 'actions'];

/** Whether an agent's card is nothing but a file. */
export const onlyAFile = (parts: object | undefined): boolean => {
    const names = Object.entries(parts ?? {}).flatMap(([name, value]) => (value === undefined || value === null ? [] : [name]));
    return names.includes('file') && names.every((name) => HANDS_OVER.includes(name));
};

/**
 * What a run made, as the chips of its answer. A thing the line draws itself has none: the agent's card (the gateway
 * keeps one card of a run) and the Workshop's thing on its stage.
 */
export const chipsOf = (made: ResultView[] | undefined, drawn: { card?: boolean; draft?: string }): ResultView[] =>
    (made ?? []).filter((one) => !(drawn.card && (one.kind === 'card' || one.kind === 'window')) && !(drawn.draft && one.draft === drawn.draft));

// ─── Its talk ───────────────────────────────────────────────────────────────────────────────

const runOf = (line: ChatLineView) => (line.card?.kind === 'run' || line.card?.kind === 'work' ? line.card : undefined);

/** The words that point at one result, and their answers. */
function saidAbout(lines: ChatLineView[], result: string): ChatLineView[] {
    const points = (line: ChatLineView) => line.about?.result === result || !!line.marks?.some((mark) => mark.result === result);
    const asked = new Set(lines.flatMap((line) => (points(line) && line.request ? [line.request] : [])));
    return lines.filter((line) => points(line) || (!!line.request && asked.has(line.request)));
}

/** The runs begun by words about one result: its talk shows all they made, and only the result itself of any other run. */
export const runsAbout = (lines: ChatLineView[], result: string): Set<string> => new Set(saidAbout(lines, result).flatMap((line) => runOf(line)?.work ?? []));

/**
 * Of a task's talk, what is about one result: the words that point at it, their answers, the runs those words began,
 * and the runs that made it.
 */
export function linesAbout(lines: ChatLineView[], result: string): ChatLineView[] {
    const runs = runsAbout(lines, result);
    const its = new Set(saidAbout(lines, result));
    return lines.filter((line) => {
        const run = runOf(line);
        return its.has(line) || (!!run && (runs.has(run.work) || !!run.results?.some((one) => one.id === result)));
    });
}

/** A line of a run with who said it: the agent that leads the run, when the line names nobody. */
export const saidByAgent = (line: ChatLineView): ChatLineView =>
    line.card?.kind === 'run' && !line.thought ? { ...line, thought: { by: 'agent', kind: 'agent', name: line.card.agent, place: line.card.place } } : line;

/** The talk in order: what the chat's column has, and the steps done between two of its items. */
export type TaskItem = ColumnItem | { kind: 'steps'; at: number; steps: TaskStep[] };

/** The steps put between the items by the time each was done; those done one after another stand together. */
export function withSteps(items: ColumnItem[], steps: TaskStep[]): TaskItem[] {
    const all: TaskItem[] = [];
    let next = 0;
    const until = (at: number) => {
        const from = next;
        while (next < steps.length && steps[next].at < at) next += 1;
        if (next > from) all.push({ kind: 'steps', at: steps[from].at, steps: steps.slice(from, next) });
    };
    for (const item of items) {
        until(item.line.at);
        all.push(item);
    }
    until(Infinity);
    return all;
}

/** The fewest items worth folding away, and how many of the newest always stay in sight. */
const FOLD_FROM = 3;
const IN_SIGHT = 4;

/**
 * Where the talk opens: the items before it are folded into one line, «Раньше: 3 шага и 6 сообщений». The newest four
 * messages stay in sight, from the person's words they answer. None: the talk is short and stands whole.
 */
export function foldAt(items: TaskItem[]): number {
    const said = items.flatMap((item, at) => (item.kind === 'steps' ? [] : [at]));
    if (said.length <= IN_SIGHT) return 0;
    let at = said[said.length - IN_SIGHT];
    while (at > 0 && !(items[at].kind === 'line' && (items[at] as { line: ChatLineView }).line.who === 'person')) at -= 1;
    return at >= FOLD_FROM ? at : 0;
}

/** How much a fold holds: messages with everything that stands with them, and steps. */
export function countOf(items: TaskItem[]): { said: number; steps: number } {
    let said = 0;
    let steps = 0;
    for (const item of items) {
        if (item.kind === 'steps') steps += item.steps.length;
        else said += 1;
    }
    return { said, steps };
}

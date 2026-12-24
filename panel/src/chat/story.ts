// How a task went, as a person would tell it (docs/plans/task-threads.md, section 10, «Подробности»). The event log keeps
// everything (docs/plans/course-and-lessons.md); here the events of a task's runs become the few things that matter, in
// their order: what was asked, the steps of the plan with what was done in each, what was asked back and answered, the
// things made, the pauses and the end. What only the hub needs (which model answered, what was said aloud) is not here:
// the page gives the log whole under «Технические подробности». No DOM and no words, as in chat/task.ts: the screen says
// it in the panel's language, and panel-check runs it as it is.

import type { CourseEvent, TaskRun, TaskState } from '../api';
import { isOver } from './task.ts';

/** What a tool was used for: a person's counts go by it. */
export type UseKind = 'search' | 'page' | 'read' | 'edit' | 'command' | 'screen' | 'other';

/** One thing done on the way: a tool used, or the doer's own words between them (`said`). */
export interface Use {
    at: number;
    kind: UseKind | 'said';
    /** What was looked for, the page's address, the file, the command, the words. */
    what: string;
    /** It was not let through. */
    refused?: boolean;
}

/** What a question came to. `given`: answered, and the log does not say how; `none`: nobody answered. */
export type Reply = 'waits' | 'yes' | 'no' | 'words' | 'given' | 'none';

/** An entry of the plan. `open`: the run ended and it was not ticked. */
export type StepState = 'working' | 'done' | 'skipped' | 'open';

interface Common {
    at: number;
    /** The run it belongs to. */
    run: string;
}

export interface Asked extends Common {
    is: 'asked';
    words: string;
}
export interface Step extends Common {
    is: 'step';
    text: string;
    state: StepState;
    /** How long it was worked at, ms, without the time the run stood; 0: ticked off with others at once. */
    took: number;
    /** The person's words put it into the plan. */
    yours: boolean;
    uses: Use[];
}
/** What was done outside any entry of a plan. */
export interface Deeds extends Common {
    is: 'deeds';
    uses: Use[];
}
export interface Question extends Common {
    is: 'question';
    text: string;
    /** What a permission was asked for: «выполнить команду». */
    wants?: string;
    /** The command itself. */
    code?: string;
    reply: Reply;
    words?: string;
    /** How long the task stood and waited for the answer, ms. */
    waited: number;
}
export interface Made extends Common {
    is: 'made';
    id: string;
    kind: string;
    title: string;
}
export type Entry =
    | Asked
    | Step
    | Deeds
    | Question
    | Made
    | (Common & { is: 'added'; words: string })
    /** `for`: how long it stood; none: it stands. `last`: until the run's end. `restart`: the hub's own stop cut it, and
     *  nobody paused it. */
    | (Common & { is: 'paused'; for?: number; last?: boolean; restart?: boolean })
    | (Common & { is: 'moved'; project?: string; title?: string })
    | (Common & { is: 'handed'; to: string })
    | (Common & { is: 'limit'; text: string })
    | (Common & { is: 'checked'; passed: number; failed: string[] })
    | (Common & { is: 'end'; state: TaskState; why?: string });

// ─── A tool ─────────────────────────────────────────────────────────────────────────────────

const ADDRESS = /^https?:\/\//i;

/** The log's word for a tool, whoever used it: an agent, a coding agent in a folder, a connection. */
const KINDS: Record<string, UseKind> = { read: 'read', search: 'read', edit: 'edit', delete: 'edit', move: 'edit', execute: 'command', fetch: 'search', other: 'other' };

const text = (value: unknown): string | undefined => (typeof value === 'string' && value.trim() ? value.trim() : undefined);

/** A tool's event as a thing done; null: thinking, or a tool of the hub's own that has no name for people. */
export function useOf(event: CourseEvent): Use | null {
    const data = event.data ?? {};
    const kind = KINDS[String(data.tool ?? '')];
    const what = text(data.command) ?? text(data.path) ?? text(data.title);
    if (!kind || !what) return null;
    const page = kind === 'search' && ADDRESS.test(what);
    return { at: event.at, kind: page ? 'page' : kind, what, ...(event.kind === 'step.denied' ? { refused: true } : {}) };
}

const ORDER: UseKind[] = ['search', 'page', 'command', 'edit', 'read', 'screen', 'other'];
/** Things one goes back to: the same page or file twice is one. */
const ONCE: UseKind[] = ['page', 'read', 'edit'];

/** «6 поисков, 9 страниц, 2 команды»: how many of each, in one order everywhere. */
export function countsOf(uses: Use[]): { kind: UseKind; count: number }[] {
    return ORDER.map((kind) => {
        const own = uses.filter((use) => use.kind === kind);
        return { kind, count: ONCE.includes(kind) ? new Set(own.map((use) => use.what)).size : own.length };
    }).filter(({ count }) => count > 0);
}

/** What is shown of the things done: the same page or file twice is one. */
export function usesShown(uses: Use[]): Use[] {
    const seen = new Set<string>();
    return uses.filter((use) => {
        if (use.kind === 'said' || !ONCE.includes(use.kind)) return true;
        const own = `${use.kind} ${use.what}`;
        return !seen.has(own) && !!seen.add(own);
    });
}

// ─── A run ──────────────────────────────────────────────────────────────────────────────────

/** The command of a question and of the tool it is about: either may be cut short. */
const sameCommand = (one: string, other: string): boolean => {
    const [a, b] = [one, other].map((command) => command.replace(/(…|\.\.\.)$/, '').trim());
    return a.startsWith(b) || b.startsWith(a);
};

const REPLIES: Record<string, Reply> = { yes: 'yes', no: 'no', choice: 'words', words: 'words' };
const OUTCOMES: Record<string, Reply> = { allowed: 'yes', done: 'yes', failed: 'yes', declined: 'no', none: 'none' };

interface PlanData {
    n?: number;
    text?: string;
    state?: string;
    yours?: boolean;
}

/** One run told: its events, the oldest first. `goesOn`: it took over from another executor, so nothing was asked anew. */
class RunStory {
    readonly told: Entry[] = [];
    private readonly steps = new Map<string, Step>();
    private step: Step | null = null;
    private question: Question | null = null;
    private handed = false;
    private why: string | undefined;
    private readonly run: TaskRun;
    /**
     * The run's own clock, for how long its steps take: it stands while a question waits and while the run is paused.
     * The hub counts the steps in a task's talk the same way (`talk/tasks.rs`, `Clock`).
     */
    private since: number | null;
    private ran = 0;

    constructor(run: TaskRun) {
        this.run = run;
        this.since = run.at;
    }

    private stands(at: number): void {
        if (this.since !== null) this.ran += Math.max(0, at - this.since);
        this.since = null;
    }

    private goes(at: number): void {
        this.since ??= at;
    }

    /** How long it went since the last tick. */
    private lap(at: number): number {
        const took = this.ran + (this.since === null ? 0 : Math.max(0, at - this.since));
        this.ran = 0;
        if (this.since !== null) this.since = at;
        return took;
    }

    private add<E extends Entry>(entry: E): E {
        this.told.push(entry);
        return entry;
    }

    private last(): Entry | undefined {
        return this.told[this.told.length - 1];
    }

    /** What is done belongs to the plan's entry under way, else stands with what was done beside it. */
    private uses(at: number): Use[] {
        if (this.step) return this.step.uses;
        const last = this.last();
        return (last?.is === 'deeds' ? last : this.add<Deeds>({ is: 'deeds', at, run: this.run.work, uses: [] })).uses;
    }

    hear(event: CourseEvent): void {
        const data = event.data ?? {};
        const { at } = event;
        const run = this.run.work;
        switch (event.kind) {
            case 'step.tool':
            case 'step.denied': {
                const use = useOf(event);
                // The command a question was about is told with the question.
                if (!use || (use.kind === 'command' && this.question?.code && sameCommand(use.what, this.question.code))) return;
                this.uses(at).push(use);
                return;
            }
            case 'touch.step':
                if (event.text) this.uses(at).push({ at, kind: 'screen', what: event.text });
                return;
            case 'step.says':
                if (event.text) this.uses(at).push({ at, kind: 'said', what: event.text });
                return;
            case 'step.chore':
                if (data.chore === 'check') this.checked(at, text(data.command) ?? '', data.ok !== false);
                return;
            case 'step.limit':
                if (event.text) this.add({ is: 'limit', at, run, text: event.text });
                return;
            case 'work.plan':
                this.plan(at, Array.isArray(data.entries) ? (data.entries as PlanData[]) : [], data.from === 'carried');
                return;
            case 'work.question':
                this.asks(event, text(data.code), text(data.wants));
                return;
            case 'work.answer':
                this.answered(event, data);
                return;
            case 'work.outcome':
                // The sheet's own word, for an answer the log keeps bare.
                if (this.question && ['waits', 'given'].includes(this.question.reply) && typeof data.word === 'string') this.settle(at, OUTCOMES[data.word] ?? this.question.reply);
                return;
            case 'work.state':
                this.state(at, text(data.change), text(data.thread), text(data.from));
                return;
            case 'work.project':
                this.moved(at, text(data.project), text(data.title));
                return;
            case 'work.made':
                this.made(at, text(data.id), text(data.kind) ?? '', event.text);
                return;
            case 'handoff':
                this.handed = true;
                this.add({ is: 'handed', at, run, to: text(data.to_system) ?? '' });
                return;
            case 'work.end':
                this.why = event.text;
                return;
        }
    }

    /** `carried`: taken over from the run before, and what that run did is told there. */
    private plan(at: number, entries: PlanData[], carried: boolean): void {
        let working: Step | null = null;
        const ticked: Step[] = [];
        entries.forEach((entry, place) => {
            const key = String(entry.n ?? place);
            const known = this.steps.get(key);
            const state: StepState = entry.state === 'done' || entry.state === 'skipped' || entry.state === 'working' ? entry.state : 'open';
            // What waits its turn is not told: it has not happened.
            if (!known && (state === 'open' || state === 'skipped')) return;
            const step = known ?? { is: 'step', at, run: this.run.work, text: entry.text ?? '', state, took: 0, yours: entry.yours === true, uses: [] };
            if (!known && !(carried && state === 'done')) this.add<Step>(step);
            if (state === 'done' && !carried && known?.state !== 'done') ticked.push(step);
            step.state = state;
            if (entry.text) step.text = entry.text;
            this.steps.set(key, step);
            if (state === 'working') working = step;
        });
        this.step = working;
        if (ticked.length === 0) return;
        // Of several ticked off at once nobody knows how long each of them took.
        const took = this.lap(at);
        if (ticked.length === 1) ticked[0].took = took;
    }

    private asks(event: CourseEvent, code: string | undefined, wants: string | undefined): void {
        const before = this.question;
        // The same question asked again is the one that waits.
        if (before?.reply === 'waits' && before.text === event.text && before.code === code) return;
        // Its command was on its way when the question stopped it.
        const uses = this.step?.uses ?? (this.last()?.is === 'deeds' ? (this.last() as Deeds).uses : []);
        const stopped = uses[uses.length - 1];
        if (code && stopped?.kind === 'command' && sameCommand(stopped.what, code)) uses.pop();
        if (this.last()?.is === 'deeds' && (this.last() as Deeds).uses.length === 0) this.told.pop();
        this.stands(event.at);
        this.question = this.add<Question>({ is: 'question', at: event.at, run: this.run.work, text: event.text ?? '', wants, code, reply: 'waits', waited: 0 });
    }

    private settle(at: number, reply: Reply, words?: string): void {
        if (!this.question) return;
        this.question.reply = reply;
        this.question.waited = Math.max(0, at - this.question.at);
        if (words) this.question.words = words;
    }

    private answered(event: CourseEvent, data: Record<string, unknown>): void {
        if (data.change === 'answered' || data.change === 'declined') {
            this.goes(event.at);
            this.settle(event.at, REPLIES[String(data.reply)] ?? 'given', event.text);
        } else if (!data.change && event.text) this.add({ is: 'added', at: event.at, run: this.run.work, words: event.text });
    }

    private state(at: number, change: string | undefined, thread: string | undefined, from: string | undefined): void {
        // A pause while a question waits is the question's own: the task stands until its answer.
        if (change === 'paused' && this.question?.reply !== 'waits') this.add({ is: 'paused', at, run: this.run.work, ...(from?.endsWith(':stop') ? { restart: true } : {}) });
        // «waits»: told to go on while its agent is away, so it stands until the agent is there (talk/pause.rs).
        if (change === 'paused' || change === 'waits') this.stands(at);
        if (change === 'resumed' || change === 'working') this.goes(at);
        if (change === 'resumed') this.unpaused(at);
        if (change === 'moved') this.moved(at, thread, undefined);
    }

    private unpaused(at: number, last?: boolean): void {
        const pause = this.told.filter((entry) => entry.is === 'paused').pop();
        if (pause?.is === 'paused' && pause.for === undefined) Object.assign(pause, { for: Math.max(0, at - pause.at), ...(last ? { last } : {}) });
    }

    /** Into a project: moved there, then named. */
    private moved(at: number, project: string | undefined, title: string | undefined): void {
        const last = this.last();
        if (last?.is === 'moved' && last.project === project) last.title = title ?? last.title;
        else this.add({ is: 'moved', at, run: this.run.work, project, title });
    }

    /** A thing changes on the way, and what it is may be known later: it is told once. */
    private made(at: number, id: string | undefined, kind: string, title: string | undefined): void {
        if (!id) return;
        const known = this.told.find((entry): entry is Made => entry.is === 'made' && entry.id === id);
        if (known) Object.assign(known, { kind, title: title ?? known.title });
        else this.add<Made>({ is: 'made', at, run: this.run.work, id, kind, title: title ?? '' });
    }

    private checked(at: number, command: string, ok: boolean): void {
        const last = this.last();
        const checks = last?.is === 'checked' ? last : { is: 'checked' as const, at, run: this.run.work, passed: 0, failed: [] };
        if (checks !== last) this.add(checks);
        if (ok) checks.passed += 1;
        else checks.failed.push(command);
    }

    /** Its end, and what an ended run leaves open. */
    end(): Entry[] {
        const { run } = this;
        const over = run.endedAt !== undefined || isOver(run);
        if (!over) return this.told;
        for (const step of this.steps.values()) if (step.state === 'working') step.state = 'open';
        if (this.question?.reply === 'waits' && isOver(run)) this.settle(run.endedAt ?? this.question.at, 'none');
        this.unpaused(run.endedAt ?? 0, true);
        // The last words of all are the answer itself, which stands above the story.
        for (const entry of [...this.told].reverse()) {
            if (entry.is !== 'deeds' && entry.is !== 'step') continue;
            while (entry.uses[entry.uses.length - 1]?.kind === 'said') entry.uses.pop();
            break;
        }
        const told = this.told.filter((entry) => entry.is !== 'deeds' || entry.uses.length > 0);
        if (this.handed) return told;
        return [...told, { is: 'end', at: run.endedAt ?? told[told.length - 1]?.at ?? run.at, run: run.work, state: run.state, why: this.why }];
    }
}

/**
 * The story of a task: its runs one after another, the events of each by time. An event of another work is not told: a
 * course goes through every work of its talk. A run that took over from another (handed) begins with no words asked.
 */
export function storyOf(runs: TaskRun[], events: CourseEvent[]): Entry[] {
    const byRun = new Map<string, CourseEvent[]>(runs.map((run) => [run.work, []]));
    for (const event of events) if (event.work) byRun.get(event.work)?.push(event);
    let handed = false;
    return runs.flatMap((run) => {
        const own = (byRun.get(run.work) ?? []).sort((a, b) => a.at - b.at || a.id - b.id);
        const story = new RunStory(run);
        for (const event of own) story.hear(event);
        const told = story.end();
        const asked: Entry[] = handed ? [] : [{ is: 'asked', at: run.at, run: run.work, words: run.words }];
        handed = told.some((entry) => entry.is === 'handed');
        return [...asked, ...told];
    });
}

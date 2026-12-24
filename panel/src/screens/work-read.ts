// What a task's «Подробности» reads (screens/work.tsx): the run its address names, the whole task with its runs and
// results, what they did from the event log, and the model's calls. Each is read again on the live channel's word, and
// every few seconds while the run goes.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, ApiError, problemOf, type CourseEvent, type ModelDeal, type ResultVersion, type ResultView, type TaskView, type WorkView } from '../api';
import { useTalkVersion } from '../chat/state';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { WORKS_POLL_MS } from './works';

export const goes = (work: WorkView | null | undefined): boolean => work?.state === 'working' || work?.state === 'queued';

export interface WorkRead {
    work: WorkView | null;
    problem: string | null;
    /** There is no such work any more. */
    gone: boolean;
    reread: () => void;
}

/** A work as it is now; `id` null: nothing to read. */
export function useWork(id: string | null): WorkRead {
    const { version } = usePanel();
    const [read, setRead] = useState<Omit<WorkRead, 'reread'>>({ work: null, problem: null, gone: false });
    const reread = usePoll({
        on: id !== null,
        every: goes(read.work) ? WORKS_POLL_MS : 0,
        version,
        settle: 1000,
        deps: [id],
        read: (signal) =>
            api
                .work(id!, signal)
                .then((work) => !signal.aborted && setRead({ work, problem: null, gone: false }))
                .catch((error) => !signal.aborted && setRead((known) => ({ ...known, problem: problemOf(error), gone: error instanceof ApiError && error.status === 404 }))),
    });
    return { ...read, reread };
}

/** The task of a work; null: it is none of «Задачи» (an app's work, a tool's); undefined: not known yet. */
export function useTask(id: string | null, live: boolean): { task: TaskView | null | undefined; reread: () => void } {
    const version = useTalkVersion();
    const [task, setTask] = useState<TaskView | null | undefined>(undefined);
    const reread = usePoll({
        on: id !== null,
        every: live ? WORKS_POLL_MS : 0,
        version,
        settle: 400,
        deps: [id],
        read: (signal) =>
            api
                .talkTask(id!, signal)
                .then((view) => !signal.aborted && setTask(view))
                .catch((error) => !signal.aborted && (error instanceof ApiError && error.status === 404 ? setTask(null) : setTask((known) => known ?? null))),
    });
    return { task, reread };
}

export interface Steps {
    events: CourseEvent[];
    /** The systems and agents the events name, by id. */
    names: Record<string, string>;
}

/** What the runs of a task did: all of it at first, then what was written since. Null: not read yet. */
export function useSteps(task: string | null, live: boolean): Steps | null {
    const { version } = usePanel();
    const known = useRef<Steps>({ events: [], names: {} });
    const [steps, setSteps] = useState<Steps | null>(null);
    usePoll({
        on: task !== null,
        every: live ? WORKS_POLL_MS : 0,
        version,
        settle: 800,
        deps: [task],
        read: async (signal) => {
            try {
                for (;;) {
                    const { events, names } = known.current;
                    const page = await api.courseOf({ task: task!, after: events[events.length - 1]?.id }, signal);
                    if (signal.aborted) return;
                    known.current = { events: [...events, ...page.events], names: { ...names, ...page.names } };
                    if (!page.next || page.events.length === 0) break;
                }
                setSteps(known.current);
            } catch {
                // A work older than the event log has no course: its page stands without one.
                if (!signal.aborted) setSteps(known.current);
            }
        },
    });
    return steps;
}

/** The versions of the results that have several, by the result's id: which run made which. */
export function useVersions(results: ResultView[]): Record<string, ResultVersion[]> {
    const [versions, setVersions] = useState<Record<string, ResultVersion[]>>({});
    const several = results.filter((result) => result.newest > 1);
    const known = several.map((result) => `${result.id}/${result.newest}`).join(' ');
    useEffect(() => {
        const abort = new AbortController();
        for (const { id } of several)
            api.result(id, undefined, abort.signal)
                .then((opened) => !abort.signal.aborted && setVersions((others) => ({ ...others, [id]: opened.versions })))
                .catch(() => undefined);
        return () => abort.abort();
    }, [known]);
    return versions;
}

/** The model's calls of every run of a work's task, the newest first; null: not read yet. */
export function useDeals(work: string | null): ModelDeal[] | null {
    const { version } = usePanel();
    const [deals, setDeals] = useState<ModelDeal[] | null>(null);
    usePoll({
        on: work !== null,
        version,
        settle: 1500,
        deps: [work],
        read: (signal) =>
            api
                .workDeals(work!, signal)
                .then((answer) => !signal.aborted && setDeals(answer.deals))
                .catch(() => undefined),
    });
    return deals;
}

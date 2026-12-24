// A long list read page by page (docs/plans/task-threads.md, section 14): its newest page is read again whole on every
// change, so an item never stands twice or gets lost; older pages are asked for once, after it.

import { useEffect, useState } from 'preact/hooks';

import { problemOf } from './api';
import { usePoll } from './poll';

/** The most the gateway is asked for at once; older items come page by page. */
const AT_ONCE = 100;

export interface Asked {
    before?: number;
    limit: number;
}

interface Pages<T> {
    /** What the list is of: another project, another sort. */
    of: string;
    page: number;
    version?: number;
    /** While it says so, the newest page is read every so many ms too. */
    every?: (items: T[]) => number;
    read: (asked: Asked, signal?: AbortSignal) => Promise<{ items: T[]; next?: number }>;
}

export function usePages<T extends { id: string }>({ of, page, version, every, read }: Pages<T>): { items: T[] | null; more: (() => void) | null; problem: string | null; reread: () => void } {
    const [limit, setLimit] = useState(page);
    const [items, setItems] = useState<T[] | null>(null);
    const [older, setOlder] = useState<T[]>([]);
    const [next, setNext] = useState<number | undefined>(undefined);
    const [olderNext, setOlderNext] = useState<number | undefined>(undefined);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        setLimit(page);
        setItems(null);
        setOlder([]);
        setNext(undefined);
        setOlderNext(undefined);
    }, [of]);
    const reread = usePoll({
        version,
        deps: [of, limit],
        every: items && every ? every(items) : 0,
        settle: 400,
        read: (signal) =>
            read({ limit }, signal)
                .then((found) => {
                    if (signal.aborted) return;
                    setItems(found.items);
                    setNext(found.next);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem(problemOf(error))),
    });
    const from = older.length > 0 ? olderNext : next;
    const more = () => {
        if (limit < AT_ONCE) return setLimit(Math.min(AT_ONCE, limit + page));
        void read({ before: from, limit: page })
            .then((found) => {
                setOlder((known) => [...known, ...found.items]);
                setOlderNext(found.next);
            })
            .catch((error) => setProblem(problemOf(error)));
    };
    const seen = new Set(items?.map((item) => item.id));
    return { items: items && [...items, ...older.filter((item) => !seen.has(item.id))], more: from === undefined ? null : more, problem, reread };
}

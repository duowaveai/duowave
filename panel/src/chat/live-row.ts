// A task's row that goes on while it stands on the screen (docs/plans/phone-tasks/README.md, section 5a): the hub says
// `work.doing` when a run does something else, at most once a second, and never what. The row of that run alone is read
// again, once for all the places it stands in: the chat, the list, the open task.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, type TaskRow } from '../api';

const places = new Map<string, Set<(row: TaskRow) => void>>();
/** The runs whose row is read now; true: it moved again meanwhile. */
const reading = new Map<string, boolean>();

/** `work.doing` of the live channel. A run nobody looks at is not read. */
export function noteWorkDoing(work?: string): void {
    if (!work || !places.has(work)) return;
    if (reading.has(work)) return void reading.set(work, true);
    reading.set(work, false);
    api.workRow(work)
        .then((row) => {
            for (const tell of [...(places.get(work) ?? [])]) tell(row);
        })
        // It ended or is not ours any more: the page's own read says so.
        .catch(() => undefined)
        .finally(() => {
            const again = reading.get(work);
            reading.delete(work);
            if (again) noteWorkDoing(work);
        });
}

/** The row as it is now: the one its page read, or a newer one of the same run. */
export function useLiveRow(row: TaskRow): TaskRow {
    const read = useRef(row);
    read.current = row;
    const [live, setLive] = useState<{ over: TaskRow; row: TaskRow } | null>(null);
    const goes = row.state === 'going';
    useEffect(() => {
        if (!goes) return;
        const tell = (next: TaskRow) => setLive({ over: read.current, row: next });
        const here = places.get(row.work) ?? new Set();
        places.set(row.work, here.add(tell));
        return () => {
            here.delete(tell);
            if (here.size === 0 && places.get(row.work) === here) places.delete(row.work);
        };
    }, [row.work, goes]);
    return live?.over === row ? live.row : row;
}

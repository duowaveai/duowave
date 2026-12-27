// Opening a task and a result from wherever they stand (docs/plans/task-threads.md, section 10). A task of a chat opens
// at the chat's side where there is room, and on the page «Задачи» where there is none: a tap on it never takes the
// talk away. A result opens on «Результаты» and remembers where it was opened from, so «Назад» leads back there.

import { useMemo } from 'preact/hooks';

import { api } from '../api';
import { usePanel } from '../shell/context';
import type { Place } from '../shell/links';
import { PANE_WIDE } from '../shell/wide';
import { taskTab } from './task';

export function useOpenTask(): (task: string) => void {
    const panel = usePanel();
    return (task) => {
        if (panel.link.section === 'chat' && matchMedia(PANE_WIDE).matches) panel.openItem('chat', panel.link.tab ?? '', panel.link.item ?? null, { task });
        else panel.openItem('tasks', taskTab(task), null);
    };
}

/** The place a result was opened from, and its name for «Назад». */
export interface CameFrom {
    place: Place;
    title: string;
}

let from: CameFrom | null = null;

/** Where the open result was opened from; none: by its address. */
export const cameFrom = (): CameFrom | null => from;

/**
 * Opens a result; `title`: the name of the place it stands in now. `mark`: with marks (screens/marks.tsx): `1` begins
 * to make them, `<line>.<n>` shows one that was sent, a key one of the list.
 */
export type OpenResult = (id: string, version?: number, mark?: string) => void;

export function useOpenResult(title: string): OpenResult {
    const panel = usePanel();
    return (id, version, mark) => {
        const here = panel.link;
        // From one result to another the way back stays the first one's.
        const inside = here.section === 'tasks' && here.tab === 'results' && !!here.item;
        if (!inside) from = { place: here, title };
        panel.openItem('tasks', 'results', id, { ...(version ? { version: String(version) } : {}), ...(mark ? { mark } : {}) });
    };
}

/** A file of the home's folders opens to be marked: from then on it is a result as any other. */
export function useMarkFile(title: string): (address: string) => Promise<void> {
    const open = useOpenResult(title);
    return async (address) => {
        const { id, version } = await api.resultOf(address);
        open(id, version, '1');
    };
}

/** The way back of an open result, read once when it opens. */
export const useCameFrom = (id: string): CameFrom | null => useMemo(cameFrom, [id]);

// The cube's window (docs/plans/simpler-hub.md, decision 10): «Мои» (everything installed, the connections and the sets)
// and «Каталог», over the place where the person is. Its address is `#/cube/<tab>/<item>`: the old addresses of the
// list and the catalog lead there (shell/links.ts), and the router opens this window for them instead of a place.

import { useEffect, useState } from 'preact/hooks';

export type CubeTab = 'mine' | 'catalog';

export interface CubeState {
    open: boolean;
    tab: CubeTab;
    /** What is open inside: a package's card. */
    item: string | null;
    query: Record<string, string>;
}

let state: CubeState = { open: false, tab: 'mine', item: null, query: {} };
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** Open the cube on a tab, at a package if named. */
export function openCube(tab: string | undefined = 'mine', item?: string | null, query: Record<string, string> = {}): void {
    state = { open: true, tab: tab === 'catalog' ? 'catalog' : 'mine', item: item ?? null, query };
    tell();
}

export function closeCube(): void {
    if (!state.open) return;
    state = { ...state, open: false, item: null, query: {} };
    tell();
}

export function cubeNow(): CubeState {
    return state;
}

export function useCube(): CubeState {
    const [, tick] = useState(0);
    useEffect(() => {
        const listener = () => tick((n) => n + 1);
        listeners.add(listener);
        return () => void listeners.delete(listener);
    }, []);
    return state;
}

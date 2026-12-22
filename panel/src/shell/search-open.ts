// The search's window is opened from the search in the top bar's corner (owner 18.12); app.tsx owns the window and
// listens here. The key works as before (shell/search.tsx `useSearchKey`).

const listeners = new Set<() => void>();

export function openSearch(): void {
    for (const listener of [...listeners]) listener();
}

export function onSearchOpen(listener: () => void): () => void {
    listeners.add(listener);
    return () => void listeners.delete(listener);
}

/** The key that opens the search here: ⌘ K on a Mac, Ctrl K elsewhere. */
export function searchKeyLabel(): string {
    const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
    return mac ? '⌘ K' : 'Ctrl K';
}

// Who asks for an install and who tells of one (docs/plans/app-windows.md): apart from the windows, so «Установить» of the
// first steps and of a link opens the app's page (apppage/host.tsx) without a circle of imports, and the pill, «Сейчас» and
// the first steps read how it goes. The installs themselves are in runs.ts.

import type { CatalogEntry } from '../api';

/** A page asked for by itself, not from the catalog and not from «Мои». */
export interface PageOpening {
    entry: CatalogEntry;
    /** Something came in: the screen it was asked from reads its own again. */
    onChanged?: () => void;
    /** The page is closed, or the install ended: whether the package itself stands here now. */
    done: (installed: boolean) => void;
    /** At the home's centre through this computer (the speaker's key), not at this hub (п. 42). */
    station?: string;
    /**
     * «Установить» was pressed earlier, while the speaker was not the centre yet (п. 63): with nothing to ask it goes at
     * once and the pill tells of it; with a question its page asks it, as always.
     */
    auto?: boolean;
}

const listeners = new Set<(opening: PageOpening) => void>();

/** Opens the page of a package of the catalog; the promise says whether it stands here when all is done. */
export function openInstallPage(entry: CatalogEntry, how: Pick<PageOpening, 'onChanged' | 'station' | 'auto'> = {}): Promise<boolean> {
    return new Promise((done) => {
        if (listeners.size === 0) return done(false);
        for (const listener of [...listeners]) listener({ entry, done, ...how });
    });
}

export function onInstallPage(listener: (opening: PageOpening) => void): () => void {
    listeners.add(listener);
    return () => {
        listeners.delete(listener);
    };
}

/** How an install goes, for those who tell of it in one line (runs.ts gives it): the pill, «Сейчас», the first steps. */
export interface InstallProgress {
    key: string;
    title: string;
    /** 0–100. */
    percent: number;
    /** How many steps ended: the first steps read the characters again after each. */
    done: number;
    finished: boolean;
    /** What stopped, in words: the install itself, an update, or only a character's voice. */
    failed: string | null;
    /** Its page is not on the screen. */
    hidden: boolean;
    /** What it is and its id: the first steps show a character on its way as a card (п. 45). */
    kind?: string;
    id?: string;
    /** Its picture, at an address this panel can read (a centre's goes through the computer). */
    image?: string | null;
}

let progress: InstallProgress | null = null;
const progressListeners = new Set<() => void>();
const showListeners = new Set<(key: string) => void>();

export function setInstallProgress(next: InstallProgress | null): void {
    progress = next;
    for (const listener of [...progressListeners]) listener();
}

export function installProgress(): InstallProgress | null {
    return progress;
}

export function onInstallProgress(listener: () => void): () => void {
    progressListeners.add(listener);
    return () => {
        progressListeners.delete(listener);
    };
}

/** Opens the page of an install on its way, by its key. */
export function showInstall(key: string): void {
    for (const listener of [...showListeners]) listener(key);
}

export function onShowInstall(listener: (key: string) => void): () => void {
    showListeners.add(listener);
    return () => {
        showListeners.delete(listener);
    };
}

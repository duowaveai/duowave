// The setup of the apps' places (docs/plans/app-places.md) is asked for from the list at the left, from «Ещё» of the dock
// and by an app itself. The list or the dock draws it (shell/places-menu.tsx) and listens here.

import { useEffect, useState } from 'preact/hooks';

import { type MenuSide, PLACES_KEY, readPlaces } from './app-places';
import { recalled } from './memory';

export interface PlacesAsked {
    /** Where the small window stands: beside the list, or over the dock. */
    door: 'list' | 'dock';
    where: MenuSide;
    /** The app whose row is meant, by its package's id. */
    app?: string;
}

let asked: PlacesAsked | null = null;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

export function openPlaces(ask: PlacesAsked): void {
    asked = { ...ask };
    tell();
}

/**
 * An app asks for its own row (`openPlaces()` of the SDK): beside the list while that stands at the side, else over the
 * dock; at the bottom's apps when it stands only there.
 */
export function openPlacesOf(app: string): void {
    const places = readPlaces(recalled(PLACES_KEY));
    const only = places.dock.includes(app) && !places.side.includes(app);
    openPlaces({ door: document.documentElement.classList.contains('k-side-pinned') ? 'list' : 'dock', where: only ? 'dock' : 'side', app });
}

/** `only`: the window that goes away by itself closes what it was opened for, not what was asked for since. */
export function closePlaces(only?: PlacesAsked): void {
    if (!asked || (only && only !== asked)) return;
    asked = null;
    tell();
}

export function usePlacesAsked(): PlacesAsked | null {
    const [, tick] = useState(0);
    useEffect(() => {
        const listener = () => tick((n) => n + 1);
        listeners.add(listener);
        return () => void listeners.delete(listener);
    }, []);
    return asked;
}

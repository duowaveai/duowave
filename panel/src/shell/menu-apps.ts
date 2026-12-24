// The apps of the menu as this browser knows them (docs/plans/app-places.md). They come a moment after the panel: until
// then their rows are drawn from what this browser kept of them the last time (a name, an icon, an address), so the list
// and the dock stand as they were left and nothing jumps. Which app stands where is the person's memory (app-places.ts).

import { useEffect, useState } from 'preact/hooks';

import { IconPackage } from '../icons';
import { onParts, partsNow } from '../plugins/loader';
import { icons } from '../sdk';
import { VIA } from '../via';
import { markOf, useMarks } from './app-marks';
import { type AppPlaces, type MenuSide, PLACES_KEY, readPlaces } from './app-places';
import { memoryRead, recalled, useRecalled, whoIsIn } from './memory';
import { type Icon, type MenuApp, menuApps, useSections } from './sections';

/** An app as a row of the list and a cell of the dock draw it. */
export interface MenuEntry {
    /** The package's id. */
    id: string;
    title: string;
    /** Its short name for the dock. */
    short?: string;
    icon: Icon;
    /** The address of its own picture, drawn instead of the icon. */
    picture?: string;
    /** The address of its page. */
    page: string;
    /** All its addresses: the row is marked at any of them. */
    pages: string[];
    /** The tab of its page that holds its settings. */
    settings?: string;
    /** The number its row carries: how many new things wait in it. Zero for an app the person made quiet. */
    news: number;
}

interface Kept {
    title: string;
    short?: string;
    icon?: string;
    picture?: string;
    page: string;
}

/** What is kept in the browser: whose, and each placed app. One for each hub this browser opens. */
interface Copy {
    who: string;
    apps: Record<string, Kept>;
}

const COPY = VIA ? `menu-apps@${VIA}` : 'menu-apps';

let copy: Copy | null = (() => {
    try {
        const kept = JSON.parse(localStorage.getItem(COPY) ?? 'null') as Copy | null;
        return kept && typeof kept.who === 'string' && kept.apps && typeof kept.apps === 'object' ? kept : null;
    } catch {
        return null;
    }
})();

/** Whether the browser's copy is of whoever is signed in now, not of the one before them. */
const copyIsTheirs = (): boolean => copy?.who === whoIsIn();

const iconNamed = (name: string | undefined): Icon => ((name && (icons as Record<string, unknown>)[name]) || IconPackage) as Icon;

function entryOf(app: MenuApp, places: AppPlaces): MenuEntry {
    const { short, settings } = app.menu || {};
    const { picture, badge = 0 } = markOf(app.id);
    const news = places.quiet?.includes(app.id) ? 0 : badge;
    return { id: app.id, title: app.title, short, icon: app.page.icon, picture, page: app.page.id, pages: [...app.pages, `app-${app.id}`], settings, news };
}

function keptEntry(id: string): MenuEntry | null {
    const kept = copyIsTheirs() ? copy?.apps[id] : undefined;
    return kept && typeof kept.title === 'string' && typeof kept.page === 'string'
        ? { id, title: kept.title, short: kept.short, icon: iconNamed(kept.icon), picture: kept.picture, page: kept.page, pages: [kept.page, `app-${id}`], news: 0 }
        : null;
}

/** The name of an app by the address of its page, while the page itself is still on its way. */
export function keptTitle(address: string): string {
    const found = Object.entries(copyIsTheirs() ? (copy?.apps ?? {}) : {}).find(([id, kept]) => kept.page === address || `app-${id}` === address);
    return found?.[1].title ?? '';
}

/** How the apps' parts stand, drawn anew when it changes. */
export function usePartsNow(): ReturnType<typeof partsNow> {
    const [, tick] = useState(0);
    useEffect(() => onParts(() => tick((n) => n + 1)), []);
    return partsNow();
}

/** The person's layout now; before the hub's answer, this browser's copy when it is theirs. */
export function placesNow(): AppPlaces {
    return readPlaces(memoryRead() || copyIsTheirs() ? recalled(PLACES_KEY) : undefined);
}

export function usePlaces(): AppPlaces {
    useRecalled(PLACES_KEY);
    return placesNow();
}

/** Every app that may stand in the menu, by its id. */
export function useMenuApps(): Map<string, MenuEntry> {
    useSections();
    useMarks();
    const places = usePlaces();
    return new Map(menuApps().map((app) => [app.id, entryOf(app, places)]));
}

/** The apps of one place in the person's order: the ones that are here, or were the last time while the parts come. */
export function useMenu(where: MenuSide): MenuEntry[] {
    const parts = usePartsNow();
    const here = useMenuApps();
    const places = usePlaces();
    return places[where].flatMap((id) => here.get(id) ?? (parts === 'here' ? null : keptEntry(id)) ?? []);
}

/** Keeps the placed apps for the next opening of the panel. */
export function keepMenu(places: AppPlaces): void {
    const placed = new Set([...places.side, ...places.dock]);
    const apps: Copy['apps'] = {};
    for (const app of menuApps()) {
        if (!placed.has(app.id)) continue;
        const { title, short, picture, page } = entryOf(app, places);
        apps[app.id] = { title, short, icon: app.page.iconName, picture, page };
    }
    const next: Copy = { who: whoIsIn(), apps };
    if (JSON.stringify(next) === JSON.stringify(copy)) return;
    copy = next;
    try {
        localStorage.setItem(COPY, JSON.stringify(next));
    } catch {
        // a private window: the rows come with the apps next time
    }
}

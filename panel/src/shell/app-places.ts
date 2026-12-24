// Where the apps stand in the menu (docs/plans/app-places.md): the list at the left and the dock at the bottom, each with
// its own apps and its own order. The layout is one person's and lies on the hub, under `app-places` of the panel's memory
// (shell/memory.ts), so all their screens show the same. Apps are named by their package's id: an app may rename its page
// and keep its place. No DOM and no hooks here: app-places.test.ts runs this module as it is.

/** Its name in the person's memory. Other sessions build on it (docs/plans/app-places.md): not to be renamed. */
export const PLACES_KEY = 'app-places';

/** «Слева» and «Внизу». */
export type MenuSide = 'side' | 'dock';

/** Where a new app goes: at the left, nowhere; none said, as the app asks (decision 4). */
export type AfterInstall = 'side' | 'none';

export interface AppPlaces {
    /** At the left, in order. */
    side: string[];
    /** At the bottom, in order: one list for all screens. */
    dock: string[];
    after?: AfterInstall;
    /** Placed once already: an app the person took away does not come back by itself. */
    seen: string[];
    /** Apps whose number the person does not want to see. */
    quiet?: string[];
}

/** What a place needs to know of an app that has a page. */
export interface PlacedApp {
    id: string;
    title: string;
    /** Built into the hub: it waits in the setup, nobody chose it (decision 7). None: an older hub that does not say. */
    builtIn?: boolean;
    /** A personal app (a messenger) that somebody else of the home installed: for this person it waits in the setup too. */
    others?: boolean;
    /** It asks for the bottom, and the hub passed the wish on (an app of the signed catalog). */
    dock?: boolean;
}

/** Up to so many rows at the left; with more, one less and «Ещё N» (decision 5). */
export const SIDE_ROWS = 6;
/** So many apps at the bottom on a computer and on a phone; with more, one less and «Ещё». */
export const DOCK_WIDE = 4;
export const DOCK_NARROW = 2;
/**
 * An app that asks for the bottom gets it while so many stand there. The dock is one list for all screens, and with a
 * third app a phone puts the second under «Ещё»: an app never pushes another one there, on any screen.
 */
export const DOCK_FREE = DOCK_NARROW;
/** Ids of apps gone from the hub are kept (an app that is off for now comes back to its place) until a list is so long. */
export const KEEP = 120;

const ids = (value: unknown): string[] => (Array.isArray(value) ? [...new Set(value.filter((id): id is string => typeof id === 'string' && id !== ''))] : []);

/** The layout as the memory holds it; anything else in its place reads as an empty one. */
export function readPlaces(value: unknown): AppPlaces {
    const kept = value && typeof value === 'object' && !Array.isArray(value) ? (value as Record<string, unknown>) : {};
    const quiet = ids(kept.quiet);
    return {
        side: ids(kept.side),
        dock: ids(kept.dock),
        ...(kept.after === 'side' || kept.after === 'none' ? { after: kept.after } : {}),
        seen: ids(kept.seen),
        ...(quiet.length > 0 ? { quiet } : {}),
    };
}

/** A list grown too long loses the apps that are not here, the oldest first. */
function trimmed(list: string[], here: Set<string>): string[] {
    let over = list.length - KEEP;
    return over <= 0 ? list : list.filter((id) => here.has(id) || over-- <= 0);
}

/** One order for every browser: by name, letter by letter (no language's own rules), then by id. */
const byName = (a: PlacedApp, b: PlacedApp): number => {
    const [one, two] = [a.title.toLowerCase(), b.title.toLowerCase()];
    if (one !== two) return one < two ? -1 : 1;
    return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
};

/**
 * Gives a place to the apps seen for the first time (decisions 4 and 7) and notes them as seen. An app stands at the left;
 * one that asks for the bottom stands there too while there is a free cell. The person's «После установки ставить» is
 * above it. A built-in app only waits in the setup, and so does somebody else's personal one. Nothing new: the same object,
 * so nothing is written.
 */
export function settle(places: AppPlaces, apps: PlacedApp[]): AppPlaces {
    // An older hub does not say which apps are built in: they wait for its update, the setup shows them meanwhile.
    const fresh = apps.filter((app) => app.builtIn !== undefined && !places.seen.includes(app.id)).sort(byName);
    if (fresh.length === 0) return places;
    const side = [...places.side];
    const dock = [...places.dock];
    for (const app of fresh) {
        if (app.builtIn || app.others || places.after === 'none') continue;
        if (!side.includes(app.id)) side.push(app.id);
        if (app.dock && !places.after && dock.length < DOCK_FREE && !dock.includes(app.id)) dock.push(app.id);
    }
    const here = new Set(apps.map((app) => app.id));
    return {
        ...places,
        side: trimmed(side, here),
        dock: trimmed(dock, here),
        seen: trimmed([...places.seen, ...fresh.map((app) => app.id)], here),
    };
}

/** Switches an app on or off in one place; switched on, it goes to the end. The person's own word: it counts as seen. */
export function put(places: AppPlaces, where: MenuSide, id: string, on: boolean): AppPlaces {
    const rest = places[where].filter((entry) => entry !== id);
    return {
        ...places,
        [where]: on ? (places[where].includes(id) ? places[where] : [...rest, id]) : rest,
        seen: places.seen.includes(id) ? places.seen : [...places.seen, id],
    };
}

/**
 * The apps of one place in the order the person made. `shown` are the ones they see; an app that is away for now keeps
 * the slot it had among them.
 */
export function reorder(places: AppPlaces, where: MenuSide, shown: string[]): AppPlaces {
    const moved = new Set(shown);
    const next = shown.filter((id) => places[where].includes(id));
    return { ...places, [where]: places[where].map((id) => (moved.has(id) ? (next.shift() ?? id) : id)) };
}

/**
 * The rows of the setup for one place: the apps that stand there in the person's order, then the others by name. While it
 * is open the rows stay as they were shown (`kept`), so a switched app does not run from under the finger. They are laid
 * out anew only when another screen moved the apps meanwhile.
 */
export function setupRows(places: AppPlaces, where: MenuSide, apps: PlacedApp[], kept: string[]): string[] {
    const here = new Set(apps.map((app) => app.id));
    const on = places[where].filter((id) => here.has(id));
    const off = apps
        .filter((app) => !on.includes(app.id))
        .sort(byName)
        .map((app) => app.id);
    const still = kept.filter((id) => here.has(id));
    const same = still.filter((id) => on.includes(id)).join(' ') === on.join(' ');
    return same ? [...still, ...off.filter((id) => !still.includes(id))] : [...on, ...off];
}

/** A row taken from one place of the list to another. */
export function moveRow(rows: string[], from: number, to: number): string[] {
    const next = [...rows];
    next.splice(to, 0, ...next.splice(from, 1));
    return next;
}

/** Switches an app in the setup: switched on, it stands where its row is, between the apps shown above and below it. */
export function switchRow(places: AppPlaces, where: MenuSide, id: string, on: boolean, rows: string[]): AppPlaces {
    const next = put(places, where, id, on);
    return on ? reorder(next, where, rows.filter((row) => next[where].includes(row))) : next;
}

/** Shows or hides an app's number. */
export function setQuiet(places: AppPlaces, id: string, quiet: boolean): AppPlaces {
    const rest = (places.quiet ?? []).filter((entry) => entry !== id);
    const { quiet: _was, ...others } = places;
    const list = quiet ? [...rest, id] : rest;
    return list.length > 0 ? { ...others, quiet: list } : others;
}

/** What is in sight where `room` fit: all of them, or one less and the rest under «Ещё». */
export function fold<T>(list: T[], room: number): { seen: T[]; under: T[] } {
    return list.length <= room ? { seen: list, under: [] } : { seen: list.slice(0, room - 1), under: list.slice(room - 1) };
}

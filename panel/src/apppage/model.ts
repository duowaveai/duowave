// What a page knows of its app and what it can do with it (docs/plans/app-windows.md): the catalog's entry, what stands
// here, its run (magicplace/runs.ts), and the actions behind the buttons. The page is the same from «Каталог», from
// «Мои» and by itself, so it reads what whoever opened it did not give.

import { useEffect, useRef, useState } from 'preact/hooks';

import { type CatalogEntry, type InstallApi, type PackageKind, type PackageView, type SetView, can, installApi, problemOf, sessionStore } from '../api';
import { newRights } from '../bus/right-kinds';
import { useMcpTitles } from '../bus/mcp-titles';
import { forgetRun, retryRun, soonAsked, startInstall, startUpdate, usePageRun, type Run } from '../magicplace/runs';
import { prepare, runsCode, type CharacterChoice, type Prepared } from '../magicplace/plan';
import { canManage, isBlocked, isInstalled } from '../screens/catalog';
import { usePanel } from '../shell/context';
import { useFolds, type FoldState } from './parts';
import { isFirst, stageOf, waitsFor, type Stage } from './stage';

/** What the screen that opens a page has at hand already. */
export interface Given {
    entry?: CatalogEntry | null;
    view?: PackageView | null;
    /** A set of the home: a person's own one is known from it alone. */
    set?: SetView | null;
    /** It is a character, by its own id: one that came with the hub is in no list of packages. */
    character?: boolean;
    /** The whole catalog. */
    all?: CatalogEntry[] | null;
    /** What stands here changed: the screen under the page reads its own again. */
    onChanged?: () => void;
}

export interface PageModel {
    id: string;
    title: string;
    kind: PackageKind;
    station?: string;
    api: InstallApi;
    entry: CatalogEntry | null;
    view: PackageView | null;
    all: CatalogEntry[];
    packages: PackageView[];
    /** The page read all it can: what it does not know is not there. */
    read: boolean;
    run: Run | null;
    stage: Stage;
    /** The page of a thing that is not here yet or has just come. */
    first: boolean;
    /** It stands here. */
    here: boolean;
    /** An app that is switched on and off, unlike a theme or a set. */
    runs: boolean;
    /** Only for a computer, and this hub is the speaker: it stands and does not run here. */
    misplaced: boolean;
    /** Who is signed in may put it in and take it out. */
    manage: boolean;
    admin: boolean;
    /** What the version in the catalog asks for over the one that stands here. */
    more: string[];
    folds: FoldState;
    busy: string | null;
    error: string | null;
    act: (what: string, action: () => Promise<unknown>) => Promise<boolean>;
    reread: () => Promise<void>;
    changed: () => void;
    /** The person did something else with it: how its last run ended is no news any more. */
    settled: () => void;
    install: (how?: { prepared?: Prepared; choice?: CharacterChoice; engine?: string | null; only?: string[] }) => Promise<void>;
    update: () => void;
    retry: () => void;
    switchOn: () => Promise<boolean>;
    switchOff: () => Promise<boolean>;
}

/** An app only for a computer, on a hub that is the speaker: not broken, only not at its place. */
export const notItsPlace = (view: PackageView | null, onStation: boolean): boolean =>
    !!view && onStation && view.runs.length > 0 && view.runs.every((place) => place === 'pc');

export function usePage({ id, station, given, title }: { id: string; station?: string; given: Given; title?: string }): PageModel {
    const panel = usePanel();
    const api = installApi(station);
    const run = usePageRun(id, station);
    const folds = useFolds();
    const [own, setOwn] = useState<{ all: CatalogEntry[] | null; packages: PackageView[] | null; station: boolean; read: boolean }>({ all: null, packages: null, station: false, read: false });
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const alive = useRef(true);
    const mayRead = !!station || can('connectors.view');
    const reread = async (): Promise<void> => {
        const [all, packages] = await Promise.all([
            given.all ? null : api.packagesCatalog().catch(() => null),
            mayRead ? api.packages().catch(() => null) : null,
        ]);
        if (!alive.current) return;
        setOwn((was) => ({
            all: all?.packages ?? was.all,
            packages: packages?.packages ?? was.packages,
            station: packages ? packages.placement === 'station' || packages.placement === 'stationServer' : was.station,
            read: true,
        }));
    };
    useEffect(() => {
        alive.current = true;
        void reread();
        return () => {
            alive.current = false;
        };
    }, [id, station, panel.version]);
    // The package came in while its run goes on: the page learns what stands here at once.
    useEffect(() => {
        if (run?.installed) void reread();
    }, [run?.installed, run?.state]);

    const all = given.all ?? own.all ?? [];
    const packages = own.packages ?? [];
    const entry = all.find((item) => item.id === id) ?? given.entry ?? run?.entry ?? null;
    const view = own.packages ? (packages.find((item) => item.id === id) ?? null) : (given.view ?? null);
    const kind: PackageKind = view?.kind ?? entry?.kind ?? (given.set ? 'set' : 'plugin');
    const rights = entry?.permissions ?? view?.permissions ?? [];
    useMcpTitles(rights);
    const here = !!view || (!!entry && isInstalled(entry)) || !!run?.installed;
    const switched = runsCode({ kind });
    const misplaced = notItsPlace(view, own.station);
    const stage = stageOf({
        run: run?.state,
        installed: here,
        blocked: !!entry && isBlocked(entry),
        broken: switched && !!view?.enabled && !misplaced && (!!view.problem || view.state === 'error'),
        waits: switched && !!view?.enabled && waitsFor(view).length > 0,
        off: switched && (view ? !view.enabled : entry?.on === false),
        update: entry?.state === 'update',
    });
    const changed = (): void => {
        given.onChanged?.();
        void reread();
    };
    const settled = (): void => {
        if (run && run.state !== 'run') forgetRun(run.key);
    };
    const act = async (what: string, action: () => Promise<unknown>): Promise<boolean> => {
        setBusy(what);
        setError(null);
        try {
            await action();
        } catch (e) {
            if (alive.current) {
                setError(problemOf(e));
                setBusy(null);
            }
            changed();
            return false;
        }
        // The button waits until the page knows what the press came to: else it says the old thing for a moment.
        given.onChanged?.();
        await reread();
        settled();
        if (alive.current) setBusy(null);
        return true;
    };
    const more = entry?.state === 'update' && view ? newRights(view.permissions, entry.permissions ?? []) : [];
    return {
        id,
        title: view?.title ?? entry?.title ?? title ?? id,
        kind,
        station,
        api,
        entry,
        view,
        all,
        packages,
        read: own.read,
        run,
        stage,
        first: isFirst(stage, run?.what),
        here,
        runs: switched,
        misplaced,
        manage: canManage(kind),
        admin: can('plugins.manage') && sessionStore.get()?.role === 'admin',
        more,
        folds,
        busy,
        error,
        act,
        reread,
        changed,
        settled,
        install: async ({ prepared, choice, engine, only } = {}) => {
            if (!entry) return;
            setError(null);
            setBusy('install');
            const ready = prepared ?? (await prepare(entry, station, only));
            if (alive.current) setBusy(null);
            startInstall({ prepared: ready, station, choice, engine, onChanged: changed });
        },
        update: () => {
            // The page names the new rights above the button, so the press gives them.
            if (entry) startUpdate({ entry, station, on: !!view?.enabled, rights: more.length > 0, onChanged: changed });
        },
        retry: () => {
            if (run) retryRun(run.key);
        },
        switchOn: async () => {
            const done = await act('on', () => api.enablePackage(id));
            if (done) soonAsked();
            return done;
        },
        switchOff: () => act('off', () => api.disablePackage(id)),
    };
}

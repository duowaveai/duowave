// The apps' rows in the list at the left and their cells in the dock (docs/plans/app-places.md): the apps the person put
// there (app-places.ts), of those that are here (menu-apps.ts).

import { useEffect, useRef, useState } from 'preact/hooks';

import { useNarrow } from '../chat/state';
import { tr } from '../i18n';
import type { DockItem } from '../kit/frame';
import { KChevronDown, KDots, KSliders } from '../kit/icons';
import { Badge, IconButton } from '../kit/parts';
import { panelSafeMode, partsNow } from '../plugins/loader';
import { AppIcon } from '../ui/app-icon';
import { hasBuiltinLogo } from '../ui/builtin-logos';
import { Sheet, useDialogFocus } from '../ui/sheet';
import { useVoiceAction } from '../voice/phrases';
import { type AppPlaces, PLACES_KEY, fold, settle } from './app-places';
import { usePanel } from './context';
import { loadPanelMemory, memoryRead, remember } from './memory';
import { type MenuEntry, keepMenu, placesNow, useMenu, useMenuApps, usePartsNow, usePlaces } from './menu-apps';
import { PLACES_OPENER, PlacesWindow, useRoom } from './places-menu';
import { PageWaits } from './page-waits';
import { closePlaces, openPlaces, usePlacesAsked } from './places-open';
import { usePressAway } from './press-away';
import { menuApps } from './sections';

/** The size of an app's picture in a row, as the tile of a project beside it, and in a cell of the dock. */
const ROW_ICON = 22;
const CELL_ICON = 20;

/** The attribute of a button that opens the setup (places-menu.tsx). */
const OPENER = { [PLACES_OPENER]: '' };

const waits = (app: MenuEntry): boolean => app.news > 0;
/** The number at the end of an app's row; nothing new, no number. */
const News = ({ app }: { app: MenuEntry }) => <Badge count={app.news} label={tr.appPlaces.news(app.news)} />;

/** Whether the list has a number that is nowhere else in sight: an app that stands in the dock too shows it there. */
export function useListWaits(): boolean {
    const dock = useMenu('dock');
    return useMenu('side').some((app) => waits(app) && !dock.some((cell) => cell.id === app.id));
}

/**
 * «Приложения» in the list, between «Общий чат» and «Проекты», with the setup beside the caption. None at the left: the
 * list is as it was without apps, the way back is «Настройки → Меню».
 */
export function SideApps({ onPick }: { onPick: () => void }) {
    const panel = usePanel();
    const apps = useMenu('side');
    const room = useRoom('side');
    const setup = usePlacesAsked()?.door === 'list';
    /** What the person pressed; until then «Ещё» unfolds by itself when the app open now is under it. */
    const [asked, setAsked] = useState<boolean | null>(null);
    // The last app taken away in the setup: the caption stays till the window beside it is closed.
    if (apps.length === 0 && !setup) return null;
    const { seen, under } = fold(apps, room);
    const opened = (app: MenuEntry): boolean => app.pages.includes(panel.section);
    const unfolded = asked ?? under.some(opened);
    const row = (app: MenuEntry) => (
        <button
            key={app.id}
            type="button"
            class="k-side-item"
            aria-current={opened(app) ? 'page' : undefined}
            onClick={() => {
                onPick();
                panel.go(app.page, '');
            }}
        >
            <AppIcon id={app.id} title={app.title} icon={app.icon} image={app.picture} size={ROW_ICON} quiet />
            <span class="k-side-l">{app.title}</span>
            <News app={app} />
        </button>
    );
    return (
        <>
            <div class="k-side-cap has-button">
                <span>{tr.one.apps}</span>
                <IconButton
                    {...OPENER}
                    kind="plain"
                    class="k-side-ib is-small"
                    icon={KSliders}
                    size={16}
                    label={tr.appPlaces.setup}
                    aria-haspopup="dialog"
                    aria-expanded={setup}
                    onClick={() => (setup ? closePlaces() : openPlaces({ door: 'list', where: 'side' }))}
                />
            </div>
            {seen.map(row)}
            {unfolded && under.map(row)}
            {under.length > 0 && (
                <button type="button" class={`k-side-item is-mute${unfolded ? ' is-unfolded' : ''}`} aria-expanded={unfolded} onClick={() => setAsked(!unfolded)}>
                    <KChevronDown size={16} />
                    <span class="k-side-l">{unfolded ? tr.appPlaces.fold : tr.appPlaces.moreCount(under.length)}</span>
                    <Badge dot={!unfolded && under.some(waits)} label={tr.appPlaces.hasNews} />
                </button>
            )}
        </>
    );
}

/** The apps' cells of the dock, after «Чат», «Задачи», «Стол»; the last one is «Ещё» when not all of them fit. */
export function useDockApps(): { cells: DockItem[]; more: preact.JSX.Element } {
    const panel = usePanel();
    const narrow = useNarrow();
    const { seen, under } = fold(useMenu('dock'), useRoom('dock'));
    const [open, setOpen] = useState(false);
    const opened = (app: MenuEntry): boolean => app.pages.includes(panel.section);
    const go = (app: MenuEntry) => {
        setOpen(false);
        panel.go(app.page, '');
    };
    const cells: DockItem[] = seen.map((app) => ({
        id: `app-${app.id}`,
        title: app.short ?? app.title,
        full: app.title,
        icon: app.icon,
        // Its own picture or its drawn logo, as in the list; an app with neither has its icon in a line, as the cells beside it.
        picture: app.picture || hasBuiltinLogo(app.id) ? <AppIcon id={app.id} title={app.title} icon={app.icon} image={app.picture} size={CELL_ICON} quiet /> : undefined,
        current: opened(app),
        count: app.news,
        badgeLabel: waits(app) ? tr.appPlaces.news(app.news) : undefined,
        onClick: () => go(app),
    }));
    if (under.length > 0) {
        const dot = under.some(waits);
        const badgeLabel = dot ? tr.appPlaces.hasNews : undefined;
        cells.push({ id: MORE, title: tr.appPlaces.more, full: tr.appPlaces.moreApps, icon: KDots, current: under.some(opened), dot, badgeLabel, expanded: open, onClick: () => setOpen(!open) });
    }
    const rows = under.map((app) => (
        <button key={app.id} type="button" class="k-menu-item" aria-current={opened(app) ? 'page' : undefined} onClick={() => go(app)}>
            <AppIcon id={app.id} title={app.title} icon={app.icon} image={app.picture} size={ROW_ICON} quiet />
            <span class="k-menu-words">{app.title}</span>
            <News app={app} />
        </button>
    ));
    const tune = (
        <button
            type="button"
            class="k-menu-item is-mute"
            onClick={() => {
                setOpen(false);
                openPlaces({ door: 'dock', where: 'dock' });
            }}
        >
            <span class="k-menu-mark">
                <KSliders size={18} />
            </span>
            <span class="k-menu-words">{tr.appPlaces.tune}</span>
        </button>
    );
    const shown = open && under.length > 0;
    const more = (
        <>
            {!shown ? null : narrow ? (
                <Sheet title={tr.appPlaces.moreApps} onClose={() => setOpen(false)}>
                    <div class="k-dock-more">
                        {rows}
                        {tune}
                    </div>
                </Sheet>
            ) : (
                <MoreMenu onClose={() => setOpen(false)}>
                    {rows}
                    {tune}
                </MoreMenu>
            )}
            <PlacesWindow door="dock" />
        </>
    );
    return { cells, more };
}

const MORE = 'more';

/** What is under «Ещё», over the dock: closed by Esc and by a press elsewhere, the cell itself shuts it as it opened it. */
function MoreMenu({ onClose, children }: { onClose: () => void; children: preact.ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    useDialogFocus(box, onClose);
    usePressAway(box, onClose, `[data-cell="${MORE}"]`);
    return (
        <div ref={box} class="k-menu k-dock-menu" role="dialog" aria-label={tr.appPlaces.moreApps}>
            {children}
        </div>
    );
}

/** The page of an app that is still on its way: its address is open already, the page comes with the app. */
export function PageComes() {
    if (usePartsNow() !== 'away') return <PageWaits />;
    return (
        <div class="k-page-comes" role="status">
            <p class="k-side-note">{tr.appPlaces.pageAway}</p>
        </div>
    );
}

/** An app of the menu answers «открой …» from any place. The bare name is the app's own: «радио» plays. */
function OpenPhrase({ title, open }: { title: string; open: () => void }) {
    useVoiceAction([tr.shell.openPhrase(title.toLowerCase())], open, false);
    return null;
}

/** The hub did not give the memory: the new apps are placed later. */
const AGAIN_MS = 15_000;
let settling = false;
let asked = false;

/** The layout with a place for each new app; null when there is none to place. */
function withNew(): AppPlaces | null {
    const now = placesNow();
    const next = settle(
        now,
        menuApps().map(({ id, title, builtIn, others, menu }) => ({ id, title, builtIn, others, dock: !!menu && !!menu.dock })),
    );
    return next === now ? null : next;
}

/**
 * Places the apps seen for the first time. The memory is read again right before: another screen of this person may have
 * moved the apps since, and an old layout written over theirs would undo it.
 */
async function settleNew(): Promise<void> {
    if (settling) {
        asked = true;
        return;
    }
    if (!withNew()) return;
    settling = true;
    asked = false;
    const read = await loadPanelMemory();
    settling = false;
    if (!read) return void window.setTimeout(() => void settleNew(), AGAIN_MS);
    const next = partsNow() === 'here' && memoryRead() ? withNew() : null;
    if (next) remember(PLACES_KEY, next);
    if (asked) void settleNew();
}

/**
 * Draws nothing: gives the new apps their places, keeps the rows for the next opening of the panel, answers the phrases.
 * Stands in the panel's own shell only, not in a widget's window on the screen.
 */
export function MenuAppsRunner() {
    const panel = usePanel();
    const parts = usePartsNow();
    const here = useMenuApps();
    const places = usePlaces();
    const ready = parts === 'here' && memoryRead() && !panelSafeMode();
    useEffect(() => {
        if (ready) void settleNew();
    }, [ready, [...here.keys()].join(' ')]);
    useEffect(() => {
        if (ready) keepMenu(places);
    });
    const placed = [...new Set([...places.side, ...places.dock])].flatMap((id) => here.get(id) ?? []);
    return (
        <>
            {placed.map((app) => (
                <OpenPhrase key={app.id} title={app.title} open={() => panel.go(app.page, '')} />
            ))}
        </>
    );
}

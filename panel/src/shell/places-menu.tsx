// The setup of the apps' places (docs/plans/app-places.md, «The setup»): which apps stand at the left and which at the
// bottom, and in what order. One list of rows with three doors: a small window beside the list or over the dock (on a
// phone a sheet), the page «Меню» of the settings, and one app's own two switches. A change is in the menu at once.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import '../kit/areas/places.css';
import { useNarrow } from '../chat/state';
import { tr } from '../i18n';
import { KClose, KGrip } from '../kit/icons';
import { IconButton, Row, Segments, Toggle } from '../kit/parts';
import { AppIcon } from '../ui/app-icon';
import { Sheet, WinRow, WinSection, useDialogFocus } from '../ui/sheet';
import { useMarks } from './app-marks';
import { DOCK_NARROW, DOCK_WIDE, type MenuSide, PLACES_KEY, SIDE_ROWS, fold, moveRow, put, reorder, setQuiet, setupRows, switchRow } from './app-places';
import { loadPanelMemory, memoryRead, remember } from './memory';
import { placesNow, useMenuApps, usePartsNow, usePlaces } from './menu-apps';
import { type PlacesAsked, closePlaces, usePlacesAsked } from './places-open';
import { usePressAway } from './press-away';

const save = (next: ReturnType<typeof placesNow>): void => remember(PLACES_KEY, next);

/** So many apps are in sight at this place on this screen. */
export function useRoom(where: MenuSide): number {
    const narrow = useNarrow();
    return where === 'side' ? SIDE_ROWS : narrow ? DOCK_NARROW : DOCK_WIDE;
}

/** What the line under the list says of how many fit on this screen. */
export function PlacesNote({ where }: { where: MenuSide }) {
    const room = useRoom(where);
    return <p class="k-places-note">{where === 'side' ? tr.appPlaces.sideNote : tr.appPlaces.dockNote(room)}</p>;
}

// ─── The rows ────────────────────────────────────────────────

/** A row in the hand: the slot it was taken from, the slot it would fall to, how far it is from its own. */
interface Held {
    id: string;
    from: number;
    to: number;
    by: number;
    /** From one row to the next: they are all alike. */
    step: number;
}

/** So near to the edge of a long list a held row makes it go on. */
const EDGE = 44;
const FALL_MS = 140;

const between = (value: number, low: number, high: number): number => Math.min(high, Math.max(low, value));

/** What scrolls the list: its own window, a sheet, a page. */
function scrollerOf(list: HTMLElement): HTMLElement {
    for (let at: HTMLElement | null = list; at; at = at.parentElement)
        if (at.scrollHeight > at.clientHeight && /auto|scroll/.test(getComputedStyle(at).overflowY)) return at;
    return document.documentElement;
}

/**
 * The apps of one place: the ones that stand here in the person's order, then the others by name, switched off. A row is
 * dragged by its dots or moved by the arrows; the switch puts it here and takes it away. `at` is the app that is meant:
 * its row is in sight and marked, its switch in focus.
 */
export function PlacesList({ where, at }: { where: MenuSide; at?: string }) {
    const t = tr.appPlaces;
    const parts = usePartsNow();
    const here = useMenuApps();
    const places = usePlaces();
    const room = useRoom(where);
    const list = useRef<HTMLUListElement>(null);
    /** The rows as they are shown: they stay so while the list is open (app-places.ts `setupRows`). */
    const kept = useRef<string[]>([]);
    const [held, setHeld] = useState<Held | null>(null);
    const [said, setSaid] = useState('');
    /** What is left to do once the rows stand anew. */
    const then = useRef<(() => void) | null>(null);
    /** Lets go of the row in the hand, when the list goes away under it. */
    const drop = useRef<(() => void) | null>(null);
    useLayoutEffect(() => {
        then.current?.();
        then.current = null;
    });
    useEffect(() => () => drop.current?.(), []);
    const rowOf = (id: string): HTMLElement | null => list.current?.querySelector<HTMLElement>(`[data-place="${CSS.escape(id)}"]`) ?? null;
    const ready = parts === 'here' && memoryRead();
    useEffect(() => {
        if (ready && at) rowOf(at)?.scrollIntoView({ block: 'center' });
    }, [ready, at]);

    if (!ready)
        return parts === 'away' ? (
            <p class="k-places-none">{t.away}</p>
        ) : (
            <p class="k-places-none" role="status" aria-label={t.appsCome}>
                <span class="k-spinner" aria-hidden="true" />
            </p>
        );
    const rows = setupRows(places, where, [...here.values()], kept.current);
    kept.current = rows;
    if (rows.length === 0) return <p class="k-places-none">{t.none}</p>;

    const on = rows.filter((id) => places[where].includes(id));
    const { under } = fold(on, room);
    const title = (id: string): string => here.get(id)?.title ?? '';
    const named = (id: string): string => (where === 'side' ? t.inSide(title(id)) : t.inDock(title(id)));
    const move = (from: number, to: number): void => {
        kept.current = moveRow(rows, from, to);
        save(reorder(placesNow(), where, kept.current));
    };

    const drag = (start: PointerEvent, id: string): void => {
        const grip = start.currentTarget as HTMLElement;
        const box = list.current;
        const from = rows.indexOf(id);
        if (start.button !== 0 || !box || rows.length < 2 || drop.current) return;
        start.preventDefault();
        const [first, second] = [...box.children] as HTMLElement[];
        const step = second.offsetTop - first.offsetTop;
        const scroller = scrollerOf(box);
        const top = scroller.scrollTop;
        const order = rows.join(' ');
        let y = start.clientY;
        let now: Held = { id, from, to: from, by: 0, step };
        let frame = 0;
        const follow = (): void => {
            const by = between(y - start.clientY + scroller.scrollTop - top, -from * step, (rows.length - 1 - from) * step);
            now = { ...now, by, to: from + Math.round(by / step) };
            setHeld(now);
        };
        const roll = (): void => {
            const seen = scroller === document.documentElement ? { top: 0, bottom: innerHeight } : scroller.getBoundingClientRect();
            const pull = y < seen.top + EDGE ? y - seen.top - EDGE : y > seen.bottom - EDGE ? y - seen.bottom + EDGE : 0;
            const was = scroller.scrollTop;
            if (pull) scroller.scrollTop = was + Math.round(between(pull, -EDGE, EDGE) / 4);
            if (scroller.scrollTop !== was) follow();
            frame = requestAnimationFrame(roll);
        };
        const end = (stands: boolean): void => {
            drop.current = null;
            cancelAnimationFrame(frame);
            grip.removeEventListener('pointermove', onMove);
            grip.removeEventListener('pointerup', onUp);
            grip.removeEventListener('pointercancel', onCancel);
            window.removeEventListener('keydown', onKey, true);
            // The rows changed under the hand, an app came or went: the slots it was measured by are not there any more.
            const to = stands && kept.current.join(' ') === order ? now.to : from;
            const rest = now.by - (to - from) * step;
            then.current = () => fall(id, rest);
            if (to !== from) move(from, to);
            setHeld(null);
        };
        const onMove = (event: PointerEvent): void => {
            y = event.clientY;
            follow();
        };
        const onUp = (): void => end(true);
        const onCancel = (): void => end(false);
        const onKey = (event: KeyboardEvent): void => {
            if (event.key !== 'Escape') return;
            // Esc lets the row go, the window stays.
            event.preventDefault();
            event.stopPropagation();
            end(false);
        };
        grip.setPointerCapture(start.pointerId);
        grip.addEventListener('pointermove', onMove);
        grip.addEventListener('pointerup', onUp);
        grip.addEventListener('pointercancel', onCancel);
        window.addEventListener('keydown', onKey, true);
        drop.current = onCancel;
        frame = requestAnimationFrame(roll);
        setHeld(now);
    };
    /** The row goes the rest of its way to the slot. */
    const fall = (id: string, rest: number): void => {
        if (!rest || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
        rowOf(id)?.animate([{ transform: `translateY(${rest}px)` }, { transform: 'none' }], { duration: FALL_MS, easing: 'ease-out' });
    };
    const arrow = (event: KeyboardEvent, id: string): void => {
        const by = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
        if (!by || held) return;
        event.preventDefault();
        const from = rows.indexOf(id);
        const to = from + by;
        if (to < 0 || to >= rows.length) return;
        // A row that is moved in the page loses the focus.
        then.current = () => rowOf(id)?.querySelector<HTMLElement>('.k-place-grip')?.focus();
        move(from, to);
        setSaid(t.moved(title(id), to + 1, rows.length));
    };
    /** How far a row stands from its slot while another is in the hand. */
    const shift = (at: number): number => {
        if (!held) return 0;
        if (at === held.from) return held.by;
        if (at > held.from && at <= held.to) return -held.step;
        return at < held.from && at >= held.to ? held.step : 0;
    };
    return (
        <>
            <ul ref={list} class={`k-places-list${held ? ' is-held' : ''}`}>
                {rows.map((id, index) => {
                    const app = here.get(id)!;
                    const stands = on.includes(id);
                    const by = shift(index);
                    const cls = `k-place-row${stands ? '' : ' is-off'}${held?.id === id ? ' is-held' : ''}${at === id ? ' is-meant' : ''}`;
                    return (
                        <li key={id} class={cls} data-place={id} style={by ? { transform: `translateY(${by}px)` } : undefined}>
                            <button
                                type="button"
                                class="k-place-grip"
                                aria-label={t.move(app.title)}
                                title={t.drag}
                                onPointerDown={(event) => drag(event, id)}
                                onKeyDown={(event) => arrow(event, id)}
                            >
                                <KGrip size={16} />
                            </button>
                            <AppIcon id={id} title={app.title} icon={app.icon} image={app.picture} size={22} quiet />
                            <span class="k-place-words">
                                <span class="k-place-name">{app.title}</span>
                                {under.includes(id) && <span class="k-place-under">{t.under}</span>}
                            </span>
                            <Toggle
                                checked={stands}
                                label={named(id)}
                                autofocus={at === id}
                                onChange={(next) => save(switchRow(placesNow(), where, id, next, rows))}
                            />
                        </li>
                    );
                })}
            </ul>
            <span class="k-places-said" role="status">
                {said}
            </span>
        </>
    );
}

// ─── The small window, on a phone a sheet ────────────────────

/** The button that opens the setup shuts it too: a press on it is not a press elsewhere. */
export const PLACES_OPENER = 'data-places-opener';

/** The setup over the page, where it was asked for (places-open.ts): the list and the dock each draw their own. */
export function PlacesWindow({ door }: { door: PlacesAsked['door'] }) {
    const asked = usePlacesAsked();
    return asked?.door === door ? <Asked key={`${asked.where} ${asked.app ?? ''}`} asked={asked} /> : null;
}

function Asked({ asked }: { asked: PlacesAsked }) {
    const t = tr.appPlaces;
    const narrow = useNarrow();
    const [where, setWhere] = useState(asked.where);
    // Another screen may have moved the apps since: the person goes on from there. The drawer the window stands beside
    // may go away with it.
    const mine = useRef(asked);
    mine.current = asked;
    useEffect(() => {
        void loadPanelMemory();
        return () => closePlaces(mine.current);
    }, []);
    const tabs: Array<{ id: MenuSide; label: string }> = [
        { id: 'side', label: t.side },
        { id: 'dock', label: t.dock },
    ];
    const rows = <PlacesList key={where} where={where} at={asked.app} />;
    const note = <PlacesNote where={where} />;
    if (narrow)
        return (
            <Sheet<MenuSide> title={t.title} tabs={tabs} tab={where} onTab={setWhere} onClose={() => closePlaces()}>
                <div class="k-places-sheet">
                    {rows}
                    {note}
                </div>
            </Sheet>
        );
    return (
        <Small door={asked.door}>
            <div class="k-places-head">
                <Segments<MenuSide> fill label={t.title} value={where} onChange={setWhere} items={tabs} />
                <IconButton kind="plain" icon={KClose} label={tr.ui.close} onClick={() => closePlaces()} />
            </div>
            <div class="k-places-body">{rows}</div>
            {note}
        </Small>
    );
}

function Small({ door, children }: { door: PlacesAsked['door']; children: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    useDialogFocus(box, () => closePlaces());
    usePressAway(box, () => closePlaces(), `[${PLACES_OPENER}]`);
    return (
        <div ref={box} class={`k-places is-${door}`} role="dialog" aria-label={tr.appPlaces.title}>
            {children}
        </div>
    );
}

// ─── One app ─────────────────────────────────────────────────

/**
 * «Где показывать»: one app's own two switches, on its window in the cube and at the end of its install, and for an app
 * that counts what is new in it a third one, its number. An app without a page of its own has none. `children` are the
 * other places it may stand at (a shortcut on the desk), `onAll` leads to the whole menu.
 */
export function AppPlacesSection({ id, onAll, children }: { id: string; onAll?: () => void; children?: ComponentChildren }) {
    const t = tr.appPlaces;
    const app = useMenuApps().get(id);
    const places = usePlaces();
    const quiet = !!places.quiet?.includes(id);
    const counts = useMarks()(id).badge !== undefined;
    const placed = !!app && memoryRead();
    if (!placed && !children) return null;
    const row = (where: MenuSide, title: string, label: string) => (
        <WinRow title={title}>
            <Toggle checked={places[where].includes(id)} label={label} onChange={(on) => save(put(placesNow(), where, id, on))} />
        </WinRow>
    );
    return (
        <WinSection title={t.where} group>
            {placed && row('side', t.whereSide, t.inSide(app.title))}
            {placed && row('dock', t.whereDock, t.inDock(app.title))}
            {children}
            {placed && (counts || quiet) && (
                <WinRow title={t.showNews} sub={t.showNewsAbout}>
                    <Toggle checked={!quiet} label={t.newsOf(app.title)} onChange={(on) => save(setQuiet(placesNow(), id, !on))} />
                </WinRow>
            )}
            {placed && onAll && <Row title={t.whole} onClick={onAll} />}
        </WinSection>
    );
}

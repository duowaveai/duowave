// Рамка виджета на столе (docs/plans/desk-widgets.md, decision 6 and «The look»): one frame for every widget, the
// desk's material (glass in «Стекло», solid in «Минимал»), no head row. Its name stands small inside at the top left,
// unless the widget draws its own top line (`ownHead`: the music's cover, an app's tile). «⋯», its menu, floats in the
// top right corner on hover, on a long press and in the desk's edit mode. A card's look paints the whole frame when it
// means something on the desk: a sky or a picture of the content (cards/look.tsx, `deskLookOf`). Упавший виджет
// прячется в своей границе ошибок. Виджет с `hideWhileEmpty` не виден вместе с рамкой, пока сам не скажет, что ему
// есть что показать (`useWidgetEmpty`).
//
// On the grid and on the computer's screen the box is the widget's size, never its content (docs/plans/desk-widgets.md,
// «Loading, empty, error»): the frame tells the widget its size (`useWidgetSize`), fades out at the bottom what does not
// fit, and draws the states inside the box: a skeleton while it loads (`WidgetSkeleton`), «Не обновилось» with
// «Повторить» when it has nothing (`WidgetProblem`), what is empty in words with one action (`WidgetNothing`), and an
// orange dot by the name when the last update failed and the old data stays (`useWidgetStale`).

import type { ComponentChildren } from 'preact';
import { createContext, Fragment } from 'preact';
import { useContext, useEffect, useRef, useState } from 'preact/hooks';

import { LISTS, shownAt } from '../cards/by-size';
import { CardLook, deskLookOf, DeskLookLayers, WidgetPaint } from '../cards/look';
import { clockOf } from '../cards/parts';
import { Button } from '../kit/parts';
import { IconChevronDown, IconChevronUp, IconClose, IconCode, IconCopy, IconDots, IconExpand, IconList, IconMonitor } from '../icons';
import { Boundary } from '../shell/slot';
import { useWorkshopEntry } from '../shell/workshop-entry';
import type { DeskWidget, WidgetSize } from '../shell/widgets';
import { tr } from '../i18n';

export interface WidgetMenu {
    hide: () => void;
    /**
     * The grid (docs/plans/desk-widgets.md, «On the computer»): the size it stands in, the sizes it takes, and a pick. A
     * size is taken only where it fits; the desk says so when it does not.
     */
    sizes?: { now: WidgetSize; list: WidgetSize[]; pick: (size: WidgetSize) => void };
    /** В ленте и столбце: на шаг раньше или позже; нет — пунктов нет. */
    earlier?: () => void;
    later?: () => void;
    /** «Установить на рабочий стол» or «Убрать с рабочего стола» (float/floats.ts); none — not this computer. */
    screen?: PopItem;
    /**
     * The window of a widget on the screen: «⋯» and a right click open the system's menu instead (the DuoWave app's,
     * desktop/src-tauri/src/floats.rs), never cut by the small window.
     */
    native?: () => void;
}

/** Рамка виджета с `hideWhileEmpty` слушает, пуст ли он; у остальных рамок слушать некому. */
const WidgetEmpty = createContext<((empty: boolean) => void) | null>(null);

/**
 * Виджет говорит рамке, есть ли ему что показать: пуст — рамка не видна (если виджет так объявлен, `hideWhileEmpty`),
 * есть что — видна. Пока читает — пусть говорит «пуст»: рамка не мелькнёт у новичка, а у остальных появится с данными.
 */
export function useWidgetEmpty(empty: boolean): void {
    const tell = useContext(WidgetEmpty);
    useEffect(() => tell?.(empty), [tell, empty]);
}

/**
 * A widget the gateway refuses to this person (docs/plans/widgets-apps.md, §8, «Who sees a widget»): an app's card
 * answers 403 when the person is outside its audience. The frame is not drawn, and its place on the desk stays empty.
 */
const WidgetRefused = createContext<((refused: boolean) => void) | null>(null);

export function useWidgetRefused(refused: boolean): void {
    const tell = useContext(WidgetRefused);
    useEffect(() => tell?.(refused), [tell, refused]);
}

/** The size a widget stands in on the desk's grid or on the computer's screen; none in a list, a feed or a chat. */
const WidgetSizeContext = createContext<WidgetSize | null>(null);

export function useWidgetSize(): WidgetSize | null {
    return useContext(WidgetSizeContext);
}

/** How many rows a widget's list shows in its size: `plain` outside a box, else the size's own count. */
export function useRowsFor(plain: number, by: Partial<Record<WidgetSize, number>>): number {
    const size = useWidgetSize();
    return size ? (by[size] ?? plain) : plain;
}

/** The last update failed and the old data stays: when it last came, and a new try. */
export interface WidgetStale {
    /** When the data shown came, in milliseconds; none, not known. */
    at?: number;
    retry: () => void;
}

const WidgetStaleContext = createContext<((stale: WidgetStale | null) => void) | null>(null);

/**
 * A widget says its last update failed while its old data stays: the frame puts an orange dot by its name, the words
 * «не обновилось» in a large widget, and «Обновлено в …» with «Повторить» in its «⋯». Null: up to date.
 */
export function useWidgetStale(stale: WidgetStale | null): void {
    const tell = useContext(WidgetStaleContext);
    const at = stale?.at;
    const retry = useRef(stale?.retry);
    retry.current = stale?.retry;
    const on = !!stale;
    useEffect(() => {
        if (!tell) return undefined;
        tell(on ? { at, retry: () => retry.current?.() } : null);
        return () => tell(null);
    }, [tell, on, at]);
}

/**
 * A skeleton in the widget's box while it loads: by its parts when they are known (a bar for a number, a line for its
 * caption, a block for a chart or a picture, lines for a list), else by its size (a big bar, a small bar, a block).
 */
export function WidgetSkeleton({ parts }: { parts?: readonly string[] | null }) {
    const size = useWidgetSize() ?? 'wide';
    const head = !parts || parts.some((part) => part === 'big' || part === 'delta');
    const cap = !parts || parts.includes('cap');
    const shown = parts ? shownAt(parts, head || cap, size) : null;
    const drawn = shown ? [...shown.first, ...shown.beside] : size === 'small' ? [] : ['block'];
    return (
        <div class={`widget-skeleton is-${size}`} role="status" aria-label={tr.ui.loadingWidget}>
            {head && <span class="widget-skeleton-bar is-big" />}
            {cap && <span class="widget-skeleton-bar is-small" />}
            {drawn.map((part, at) =>
                LISTS.includes(part as never) ? (
                    <span key={at} class="widget-skeleton-lines">
                        {Array.from({ length: size === 'small' ? 2 : 3 }, (_, line) => (
                            <span key={line} class="widget-skeleton-bar" />
                        ))}
                    </span>
                ) : (
                    <span key={at} class={`widget-skeleton-block${part === 'buttons' || part === 'choice' || part === 'toggle' || part === 'input' ? ' is-act' : ''}`} />
                ),
            )}
        </div>
    );
}

/**
 * It has nothing to show because its update failed: «Не обновилось» (or its own `title`), the reason when there is
 * room, «Повторить».
 */
export function WidgetProblem({ title, reason, retry }: { title?: string; reason?: string | null; retry?: () => void }) {
    const size = useWidgetSize();
    return (
        <div class="widget-state is-problem" role="alert">
            <p class="widget-state-title">{title ?? tr.ui.notUpdated}</p>
            {reason && size !== 'small' && <p class="widget-state-words">{reason}</p>}
            {retry && (
                <Button size="sm" kind="outline" onClick={retry}>
                    {tr.ui.retryUpdate}
                </Button>
            )}
        </div>
    );
}

/** It is empty: said in words inside its box, with one action when there is one («Указать город»). */
export function WidgetNothing({ words, action }: { words: string; action?: { label: string; act: () => void } }) {
    return (
        <div class="widget-state is-empty">
            <p class="widget-state-words">{words}</p>
            {action && (
                <Button size="sm" kind="outline" onClick={action.act}>
                    {action.label}
                </Button>
            )}
        </div>
    );
}

/** Whether what the body holds is taller than its box: the frame fades out its bottom. Watched only in a box. */
function useCut(body: { current: HTMLElement | null }, boxed: boolean): boolean {
    const [cut, setCut] = useState(false);
    useEffect(() => {
        const box = body.current;
        if (!boxed || !box || typeof ResizeObserver === 'undefined') {
            setCut(false);
            return undefined;
        }
        const check = () => setCut(box.scrollHeight > box.clientHeight + 1);
        const sizes = new ResizeObserver(check);
        const watch = () => {
            sizes.disconnect();
            sizes.observe(box);
            for (const child of Array.from(box.children)) sizes.observe(child);
            check();
        };
        const kids = new MutationObserver(watch);
        kids.observe(box, { childList: true });
        watch();
        return () => {
            sizes.disconnect();
            kids.disconnect();
        };
    }, [boxed]);
    return cut;
}

type MenuIcon = (props: { size?: number }) => preact.JSX.Element;

/** One of the two small buttons at the end of a row: «−» and «+» of «Ширина», «↑» and «↓» of «Место». */
export interface PopStep {
    label: string;
    icon: MenuIcon;
    /** None: this way is closed (the first place has no «earlier»), the button is shown but not pressed. */
    act?: () => void;
}

/** One of the small buttons of a choice row («Размер»): its picture shows it, its words name it in a hint and aloud. */
export interface PopChoice {
    label: string;
    picture: ComponentChildren;
    chosen: boolean;
    act: () => void;
}

/** An item of a «⋯» menu: a button, or a link opened in a new tab (`href`). */
export interface PopItem {
    label: string;
    act?: () => void;
    href?: string;
    disabled?: boolean;
    /** A small picture before the words. */
    icon?: MenuIcon;
    /** Starts a group: a thin line above it, unless it is the first. */
    apart?: boolean;
    /** Takes something away: in the warning colour. */
    danger?: boolean;
    /** A row with two small buttons at its end instead of one action; the menu stays open while they are pressed. */
    steps?: [PopStep, PopStep];
    /** A row with one small button per choice at its end, the chosen one filled; the menu stays open, as with `steps`. */
    choices?: PopChoice[];
}

/**
 * A «⋯» menu: opens under its button, closes on a tap elsewhere and on Esc; `note` — a line above the items. The
 * widgets' menu below and the rows of «Помощники» (screens/helpers.tsx) share it.
 */
export function PopMenu({ label, menuLabel = label, note, items }: { label: string; menuLabel?: string; note?: string; items: PopItem[] }) {
    const [open, setOpen] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (!open) return;
        const away = (event: PointerEvent) => {
            if (!box.current?.contains(event.target as Node)) setOpen(false);
        };
        const key = (event: KeyboardEvent) => {
            if (event.key === 'Escape') {
                event.preventDefault();
                setOpen(false);
            }
        };
        window.addEventListener('pointerdown', away, true);
        window.addEventListener('keydown', key, true);
        return () => {
            window.removeEventListener('pointerdown', away, true);
            window.removeEventListener('keydown', key, true);
        };
    }, [open]);
    if (items.length === 0) return null;
    return (
        <div class="widget-menu-box" ref={box}>
            <button class="widget-more" aria-label={label} aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen(!open)} data-no-drag>
                <IconDots size={16} />
            </button>
            {open && (
                <div class="widget-menu menu" role="menu" aria-label={menuLabel}>
                    {note && (
                        <p class="widget-menu-note" aria-hidden="true">
                            {note}
                        </p>
                    )}
                    {items.map((item, at) => (
                        <Fragment key={item.label}>
                            {item.apart && at > 0 && <div class="widget-menu-line" role="separator" />}
                            <PopRow item={item} close={() => setOpen(false)} />
                        </Fragment>
                    ))}
                </div>
            )}
        </div>
    );
}

/** One line of a «⋯» menu: a link, a row with small buttons (two steps or a choice), or a button. */
function PopRow({ item, close }: { item: PopItem; close: () => void }) {
    const Icon = item.icon;
    const words = (
        <>
            {Icon && (
                <span class="widget-menu-icon">
                    <Icon size={16} />
                </span>
            )}
            <span>{item.label}</span>
        </>
    );
    const kind = `tab-more-item${item.danger ? ' is-danger' : ''}`;
    if (item.href)
        return (
            <a role="menuitem" class={kind} href={item.href} target="_blank" rel="noreferrer" onClick={close}>
                {words}
            </a>
        );
    if (item.steps)
        return (
            <div class={`${kind} widget-menu-steps`} role="group" aria-label={item.label}>
                {words}
                <span class="widget-menu-step-pair">
                    {item.steps.map((step) => (
                        <button key={step.label} role="menuitem" class="widget-menu-step" aria-label={step.label} title={step.label} disabled={!step.act} onClick={step.act}>
                            <step.icon size={14} />
                        </button>
                    ))}
                </span>
            </div>
        );
    if (item.choices)
        return (
            <div class={`${kind} widget-menu-steps`} role="group" aria-label={item.label}>
                {words}
                <span class="widget-menu-step-pair">
                    {item.choices.map((choice) => (
                        <button
                            key={choice.label}
                            role="menuitemradio"
                            aria-checked={choice.chosen}
                            class="widget-menu-step widget-menu-pick"
                            aria-label={choice.label}
                            title={choice.label}
                            onClick={choice.act}
                        >
                            {choice.picture}
                        </button>
                    ))}
                </span>
            </div>
        );
    return (
        <button
            role="menuitem"
            class={kind}
            disabled={item.disabled}
            onClick={() => {
                close();
                item.act?.();
            }}
        >
            {words}
        </button>
    );
}

/** A size's words: in the menu, in «Примерка». */
export function sizeWord(size: WidgetSize): string {
    return size === 'small' ? tr.ui.sizeSmall : size === 'wide' ? tr.ui.sizeWide : size === 'tall' ? tr.ui.sizeTall : tr.ui.sizeLarge;
}

/** A size's shape: its cells, four points each (the «⋯» menu's «Размер», «Примерка»). */
export function SizePicture({ size }: { size: WidgetSize }) {
    return <span class={`widget-menu-size is-${size}`} aria-hidden="true" />;
}

/**
 * The widget's «⋯» in three groups (the owner's variant А, 20.12): its place — «Ширина − +» on a free desk, «Место ↑ ↓»
 * in a column, the whole row on a project's desk — then where else it goes — «Установить на рабочий стол» or «Убрать с
 * рабочего стола», «Открыть в мастерской» or «Сделать свою копию» — and «Убрать со стола» apart, in the warning colour.
 * They work outside the desk's edit mode too: a choice in a menu is no move by accident (docs/plans/simpler-hub.md,
 * decision 12).
 */
function Menu({ title, menu, plugin, stale }: { title: string; menu: WidgetMenu; plugin?: string; stale?: WidgetStale | null }) {
    // An app of one's own opens in the workshop, one from the catalog gives a copy (owner 19.12): before «Убрать со стола».
    const workshop = useWorkshopEntry(plugin);
    if (menu.native)
        return (
            <div class="widget-menu-box">
                <button class="widget-more" aria-label={tr.ui.widgetMore(title)} aria-haspopup="menu" onClick={menu.native} data-no-drag>
                    <IconDots size={16} />
                </button>
            </div>
        );
    const items: PopItem[] = [];
    // Its last update failed: a new try first (docs/plans/desk-widgets.md, «Loading, empty, error»).
    if (stale) items.push({ label: tr.ui.retryUpdate, act: stale.retry });
    // «Размер» in one row of shapes (the owner, 21.12): four rows of words were too long a list.
    const sizes = menu.sizes;
    if (sizes)
        items.push({
            label: tr.ui.sizeRow,
            icon: IconExpand,
            apart: !!stale,
            choices: sizes.list.map((size) => ({
                label: sizeWord(size),
                picture: <SizePicture size={size} />,
                chosen: size === sizes.now,
                act: () => sizes.pick(size),
            })),
        });
    if (menu.earlier || menu.later)
        items.push({
            label: tr.ui.placeRow,
            icon: IconList,
            steps: [
                { label: tr.ui.moveEarlier, icon: IconChevronUp, act: menu.earlier },
                { label: tr.ui.moveLater, icon: IconChevronDown, act: menu.later },
            ],
        });
    const elsewhere: PopItem[] = [];
    if (menu.screen) elsewhere.push({ icon: IconMonitor, ...menu.screen });
    if (workshop) elsewhere.push({ label: workshop.label, act: workshop.act, icon: workshop.kind === 'open' ? IconCode : IconCopy });
    if (elsewhere.length > 0) items.push({ ...elsewhere[0], apart: true }, ...elsewhere.slice(1));
    items.push({ label: tr.ui.removeFromDesk, act: menu.hide, icon: IconClose, danger: true, apart: true });
    const note = stale?.at ? tr.ui.updatedAt(clockOf(stale.at)) : undefined;
    return <PopMenu label={tr.ui.widgetMore(title)} menuLabel={tr.ui.widgetMenuLabel(title)} note={note} items={items} />;
}

/** How long a finger rests on a widget before its «⋯» shows (there is no hover on a touch screen). */
const PRESS_MS = 450;

/**
 * A long press on a touch screen shows the widget's «⋯» until a tap elsewhere: the touch screen's hover. A finger that
 * moves scrolls the desk and shows nothing.
 */
function usePress(box: { current: HTMLElement | null }) {
    const [pressed, setPressed] = useState(false);
    const timer = useRef<number | undefined>(undefined);
    const from = useRef<{ x: number; y: number } | null>(null);
    const stop = () => {
        window.clearTimeout(timer.current);
        from.current = null;
    };
    useEffect(() => stop, []);
    useEffect(() => {
        if (!pressed) return undefined;
        const away = (event: PointerEvent) => {
            if (!box.current?.contains(event.target as Node)) setPressed(false);
        };
        window.addEventListener('pointerdown', away, true);
        return () => window.removeEventListener('pointerdown', away, true);
    }, [pressed]);
    return {
        pressed,
        onPointerDown: (event: PointerEvent) => {
            if (event.pointerType !== 'touch') return;
            stop();
            from.current = { x: event.clientX, y: event.clientY };
            timer.current = window.setTimeout(() => setPressed(true), PRESS_MS);
        },
        onPointerMove: (event: PointerEvent) => {
            if (from.current && Math.hypot(event.clientX - from.current.x, event.clientY - from.current.y) > 8) stop();
        },
        onPointerUp: stop,
        onPointerCancel: stop,
    };
}

export function WidgetFrame({
    widget,
    menu,
    children,
    grip,
    handle,
    fresh,
    size,
    placed,
    onEmpty,
    onRefused,
}: {
    widget: DeskWidget;
    /** Its «⋯»; none, a sample of it (in «Примерка»): no «⋯». */
    menu?: WidgetMenu;
    children: ComponentChildren;
    /** Окно виджета на экране: за имя (или за верх виджета без имени) его перетаскивают. */
    grip?: (event: PointerEvent) => void;
    /** The desk's edit mode: the whole widget is the handle, its own buttons rest; «⋯» stays over it. */
    handle?: (event: PointerEvent) => void;
    /** Сел на стол из «Примерки» меньше суток назад: метка «новый». */
    fresh?: boolean;
    /** The size it stands in on the grid; none, its own. */
    size?: WidgetSize;
    /**
     * It stands in its cells on the grid: shown even when it has nothing to show (docs/plans/desk-widgets.md, decision
     * 9). Before that a widget with `hideWhileEmpty` is hidden while empty.
     */
    placed?: boolean;
    /** Told whether it is empty, for a widget with `hideWhileEmpty`: the grid gives it cells once it has something. */
    onEmpty?: (empty: boolean) => void;
    /** Told whether the gateway refuses the widget to this person: its frame is not drawn then. */
    onRefused?: (refused: boolean) => void;
}) {
    const title = widget.title ?? widget.id;
    // Карточка с видом (look) красит весь виджет, если на столе он что-то значит: небо или картинку.
    const [paint, setPaint] = useState<{ app: string; look: CardLook } | null>(null);
    // Пустой виджет с `hideWhileEmpty` не виден, но отрисован: он читает своё и скажет, когда появится что показать.
    const [empty, setEmpty] = useState(!!widget.hideWhileEmpty);
    const [refused, setRefused] = useState(false);
    const [stale, setStale] = useState<WidgetStale | null>(null);
    const hidden = (!!widget.hideWhileEmpty && empty && !placed) || refused;
    const tell = useRef(onEmpty);
    tell.current = onEmpty;
    useEffect(() => tell.current?.(empty), [empty]);
    const tellRefused = useRef(onRefused);
    tellRefused.current = onRefused;
    useEffect(() => tellRefused.current?.(refused), [refused]);
    const look = paint ? deskLookOf(paint.look) : null;
    const box = useRef<HTMLElement>(null);
    const inner = useRef<HTMLDivElement>(null);
    const { pressed, ...press } = usePress(box);
    // In a box (the grid, the computer's screen) the widget draws for its size, and what does not fit fades out.
    const boxed = size ?? null;
    const cut = useCut(inner, !!boxed);
    const body = (
        <Boundary name={widget.key} fallback={<p class="t-caption m-0">{tr.ui.widgetFailed}</p>}>
            <WidgetSizeContext.Provider value={boxed}>
                <WidgetStaleContext.Provider value={setStale}>
                    <WidgetRefused.Provider value={setRefused}>
                        <WidgetEmpty.Provider value={widget.hideWhileEmpty ? setEmpty : null}>{children}</WidgetEmpty.Provider>
                    </WidgetRefused.Provider>
                </WidgetStaleContext.Provider>
            </WidgetSizeContext.Provider>
        </Boundary>
    );
    const shownSize = size ?? widget.size;
    const staleDot = stale && (
        <span class={`widget-stale${widget.ownHead ? ' is-corner' : ''}`} role="img" aria-label={tr.ui.staleDot} title={tr.ui.staleDot}>
            {shownSize === 'large' && !widget.ownHead && <span class="widget-stale-words">{tr.ui.staleWord}</span>}
        </span>
    );
    const { icon: Icon } = widget;
    const grab = grip ? (event: Event) => grip(event as PointerEvent) : undefined;
    return (
        <section
            ref={box}
            class={`widget widget-${shownSize}${boxed ? ' is-boxed' : ''}${widget.plugin === 'core' ? ' is-core' : ''}${widget.ownHead ? ' is-own-head' : ''}${look ? ' widget-painted' : ''}${fresh ? ' is-fresh' : ''}${pressed ? ' is-pressed' : ''}`}
            aria-label={title}
            hidden={hidden}
            onPointerDown={(event) => press.onPointerDown(event as PointerEvent)}
            onPointerMove={(event) => press.onPointerMove(event as PointerEvent)}
            onPointerUp={press.onPointerUp}
            onPointerCancel={press.onPointerCancel}
        >
            {look && paint && <DeskLookLayers app={paint.app} look={look} />}
            {handle && <span class="widget-handle" aria-hidden="true" onPointerDown={(event) => handle(event as PointerEvent)} />}
            {widget.ownHead ? (
                <>
                    {grab && <span class="widget-grab" aria-hidden="true" onPointerDown={grab} />}
                    {fresh && <span class="widget-fresh is-corner">{tr.ui.fresh}</span>}
                    {staleDot}
                </>
            ) : (
                <p class={`widget-name${grab ? ' widget-grip' : ''}`} onPointerDown={grab}>
                    {Icon && <Icon size={14} />}
                    <span class="widget-title">{title}</span>
                    {widget.alert && <span class="widget-alert">{widget.alert}</span>}
                    {staleDot}
                    {fresh && <span class="widget-fresh">{tr.ui.fresh}</span>}
                </p>
            )}
            <div class={`widget-body${cut ? ' is-cut' : ''}`} ref={inner}>
                <WidgetPaint.Provider value={setPaint}>{body}</WidgetPaint.Provider>
            </div>
            {menu && (
                <div class="widget-tools">
                    <Menu title={title} menu={menu} plugin={widget.plugin} stale={stale} />
                </div>
            )}
        </section>
    );
}

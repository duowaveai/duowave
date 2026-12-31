import { Component, ComponentChildren, RefObject } from 'preact';
import { createPortal } from 'preact/compat';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { IconChevronLeft, IconClose } from '../icons';
import { KCheck, KDots } from '../kit/icons';
import { Segments } from '../kit/parts';
import { VIA } from '../via';
import { tr } from '../i18n';
import { useUid } from '../kit/uid';

/** Номер окна по первой отрисовке: внешнее рисуется раньше вложенного, позже открытое — позже. */
let drawn = 0;
/** Открытые окна: Esc закрывает только верхнее — с самым большим номером. */
const open = new Set<number>();

/**
 * Слово пульта колонки во фрейме окна помощника (via.ts) его странице: открыт первый шит (`open: true`) или закрыт
 * последний (`open: false`). Затемнение шита закрывает только фрейм — остальную страницу затемняет она
 * (shell/station-window.tsx).
 */
export const SHEET_MESSAGE = 'duowave:sheet';
/** Слово страницы помощника пульту во фрейме: нажали на её затемнение или Esc у неё — закрыть верхний шит. */
export const DISMISS_MESSAGE = 'duowave:dismiss';

/** Пульт колонки во фрейме окна помощника: его шиты — внутри фрейма. */
const framed = !!VIA && window.parent !== window;

/** Открытые затемнения во фрейме: слой, номер отрисовки и как закрыть нажатием мимо. */
interface Shown {
    order: number;
    confirm: boolean;
    dismiss: { current?: () => void };
}
const shown: Shown[] = [];

/** Сказать странице помощника, есть ли во фрейме шит. Её уже нет (окно закрыли) — некому. */
function tellHelper(isOpen: boolean): void {
    try {
        window.parent.postMessage({ type: SHEET_MESSAGE, open: isOpen }, location.origin);
    } catch {
        // некому сказать
    }
}

/** Страница помощника просит закрыть верхний шит: вопрос ask() над шитом, иначе позже открытый. */
function onHelperMessage(event: MessageEvent): void {
    if (event.source !== window.parent || event.origin !== location.origin) return;
    if ((event.data as { type?: unknown } | null)?.type !== DISMISS_MESSAGE) return;
    let top: Shown | null = null;
    for (const entry of shown) {
        const above = !top || (entry.confirm !== top.confirm ? entry.confirm : entry.order > top.order);
        if (above) top = entry;
    }
    top?.dismiss.current?.();
}

/** Фрейм уходит (перезагрузка, другой адрес): его шитов больше нет — затемнение снаружи не должно остаться. */
function onPageHide(): void {
    tellHelper(false);
}

// Новый пульт во фрейме начинает без шитов: если прежний ушёл, не сказав, затемнение снаружи снимается сейчас.
if (framed) tellHelper(false);

/**
 * Затемнение открылось во фрейме: первое — сказать странице помощника и слушать её; последнее закрылось — снова.
 * Говорится в том же кадре, что рисуется шит (useLayoutEffect), иначе страница кадр-другой затемнена не так, как фрейм.
 * «Шитов нет» — после всех правок этого кадра (микрозадача): шит, который другой сменил за один рендер (карточка
 * каталога → карточка поставленного персонажа), не снимает затемнение снаружи даже на кадр.
 */
function useHelperSees(layer: Layer, onDismiss?: () => void): void {
    const order = useRef(0);
    if (!order.current) order.current = ++drawn;
    const dismiss = useRef(onDismiss);
    dismiss.current = onDismiss;
    useLayoutEffect(() => {
        if (!framed) return;
        const entry: Shown = { order: order.current, confirm: layer === 'confirm', dismiss };
        shown.push(entry);
        if (shown.length === 1) {
            window.addEventListener('message', onHelperMessage);
            window.addEventListener('pagehide', onPageHide);
            tellHelper(true);
        }
        return () => {
            shown.splice(shown.indexOf(entry), 1);
            if (shown.length === 0)
                queueMicrotask(() => {
                    if (shown.length > 0) return;
                    window.removeEventListener('message', onHelperMessage);
                    window.removeEventListener('pagehide', onPageHide);
                    tellHelper(false);
                });
        };
    }, []);
}

/**
 * Окно поверх экрана: фокус уходит внутрь — на отмеченное data-autofocus, на выбранное, иначе на первое доступное, —
 * Esc закрывает, а при закрытии фокус возвращается туда, откуда окно открыли. Окна друг над другом (вопрос ask() над
 * шитом или над «+») Esc закрывает по одному, начиная с верхнего; Esc, который уже забрал кто-то внутри (список,
 * меню), окно не закрывает.
 */
export function useDialogFocus(panel: RefObject<HTMLElement>, onClose: () => void): void {
    const closeRef = useRef(onClose);
    closeRef.current = onClose;
    const order = useRef(0);
    if (!order.current) order.current = ++drawn;
    useEffect(() => {
        const self = order.current;
        open.add(self);
        const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        const root = panel.current;
        const target =
            root?.querySelector<HTMLElement>('[data-autofocus]:not([disabled])') ??
            root?.querySelector<HTMLElement>('[aria-checked="true"]:not([disabled])') ??
            root?.querySelector<HTMLElement>('button:not([disabled]), input:not([disabled])');
        target?.focus();
        // A name to change is selected whole, so that typing takes its place.
        if (target instanceof HTMLInputElement && target.dataset.autofocus !== undefined) target.select();
        const onKey = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented || Math.max(...open) !== self) return;
            event.preventDefault();
            closeRef.current();
        };
        window.addEventListener('keydown', onKey);
        return () => {
            window.removeEventListener('keydown', onKey);
            open.delete(self);
            opener?.focus();
        };
    }, []);
}

/**
 * Слой окна. Порядок слоёв пульта (ui/desk.css): окно раздела 15 < док 18 < верхняя строка 20 < «Ещё» 21 < окно на
 * телефоне 25 < «+», «Колонки», разделы на телефоне 30 < шиты 40 < вопросы ask() 50. Окно колонки у помощника, пока в
 * его фрейме открыт шит, — 41: над затемнением страницы (ui/glass.css, .frame-scrim), под её вопросами.
 */
export type Layer = 'sheet' | 'confirm';

interface FailedProps {
    /** Класс затемнения — того же слоя, что у упавшего окна. */
    backdrop: string;
    /** Закрыть упавшее окно; без него оно просто прячется. */
    onClose?: () => void;
    children: ComponentChildren;
}

/**
 * Граница ошибок окна поверх пульта. Портал рисует его отдельным корнем Preact, и ошибка внутри (в эффекте, после
 * ответа API) до границ раздела или плагина снаружи не доходит: без своей границы она остановила бы пульт. Упавшее
 * окно говорит об этом коротко и закрывается, пульт работает дальше.
 */
class OverlayBoundary extends Component<FailedProps, { failed: boolean; closed: boolean }> {
    state = { failed: false, closed: false };
    private button: HTMLButtonElement | null = null;

    static getDerivedStateFromError(): { failed: boolean } {
        return { failed: true };
    }

    componentDidCatch(error: unknown): void {
        console.error('Пульт: окно поверх упало и закрыто', error);
    }

    componentDidUpdate(_: FailedProps, before: { failed: boolean }): void {
        if (this.state.failed && !before.failed) this.button?.focus();
    }

    render() {
        if (!this.state.failed) return this.props.children;
        if (this.state.closed) return null;
        const close = () => {
            this.setState({ closed: true });
            this.props.onClose?.();
        };
        return (
            <div
                class={this.props.backdrop}
                onClick={(event) => {
                    if (event.target === event.currentTarget) close();
                }}
            >
                <section role="alertdialog" aria-modal="true" aria-label={tr.ui.sheetFailedTitle} class="k-win is-dialog">
                    <h2 class="k-confirm-title">{tr.ui.sheetFailedTitle}</h2>
                    <p class="k-confirm-text">{tr.ui.sheetFailedAbout}</p>
                    <div class="k-confirm-actions">
                        <button
                            ref={(node) => {
                                this.button = node;
                            }}
                            type="button"
                            class="k-btn k-btn-dark"
                            onClick={close}
                        >
                            {tr.ui.close}
                        </button>
                    </div>
                </section>
            </div>
        );
    }
}

// ─── One window at a time ────────────────────────────────────
// A window opened from a window takes its place and shows «‹ Назад» with the name of the one below (docs/plans/
// one-interface.md, stage 9; boards `PcWindow`, `PcWindowBack`). Only a short confirm lies over a window.

interface Stacked {
    id: number;
    title: string;
    close: { current: () => void };
}
const stack: Stacked[] = [];
const stackListeners = new Set<() => void>();
let stackIds = 0;

function stackChanged(): void {
    for (const listener of [...stackListeners]) listener();
}

/** This window's place in the stack: hidden under a newer one, and the title of the one below it. */
export function useStacked(on: boolean, title: string, onClose: () => void): { hidden: boolean; below: string | null; closeAll: () => void } {
    const id = useRef(0);
    if (!id.current) id.current = ++stackIds;
    const close = useRef(onClose);
    close.current = onClose;
    const [, setTick] = useState(0);
    useLayoutEffect(() => {
        if (!on) return;
        const entry: Stacked = { id: id.current, title, close };
        stack.push(entry);
        const listener = () => setTick((tick) => tick + 1);
        stackListeners.add(listener);
        stackChanged();
        return () => {
            stackListeners.delete(listener);
            const at = stack.indexOf(entry);
            if (at >= 0) stack.splice(at, 1);
            stackChanged();
        };
    }, [on]);
    const at = on ? stack.findIndex((entry) => entry.id === id.current) : -1;
    if (at >= 0) stack[at].title = title;
    return {
        hidden: at >= 0 && at < stack.length - 1,
        below: at > 0 ? stack[at - 1].title : null,
        // «Закрыть» in a window opened from a window closes them all, the newest first.
        closeAll: () => {
            for (const entry of [...stack].reverse()) entry.close.current();
        },
    };
}

/**
 * Затемнение и окно поверх пульта. Рисуется в конце <body>, а не там, где его открыли: у свободного стола и у окон
 * разделов бывает transform, и position: fixed внутри них держался бы за них, а не за экран. Контекст пульта (Preact)
 * проходит и сюда. Нажатие на само затемнение — onDismiss. Окно упало — вместо него короткое «не открылось» с
 * «Закрыть» (onClose, без него — onDismiss). В окне колонки у помощника (фрейм) затемнение закрывает только фрейм:
 * страница помощника узнаёт о нём (SHEET_MESSAGE) и затемняет остальное, а нажатие на её затемнение приходит сюда тем
 * же onDismiss.
 */
export function Overlay({
    layer = 'sheet',
    scrim,
    hidden,
    onDismiss,
    onClose,
    children,
}: {
    layer?: Layer;
    /** Дополнительный класс затемнения. */
    scrim?: string;
    /** Under a newer window: kept, not shown. */
    hidden?: boolean;
    onDismiss?: () => void;
    /** Закрыть окно совсем: у упавшего — его «Закрыть», даже когда нажатие мимо окно не закрывает. */
    onClose?: () => void;
    children: ComponentChildren;
}) {
    const backdrop = `k-scrim${layer === 'confirm' ? ' is-confirm' : ''}${hidden ? ' is-hidden' : ''}${scrim ? ` ${scrim}` : ''}`;
    useHelperSees(layer, onDismiss);
    return createPortal(
        <OverlayBoundary backdrop={backdrop} onClose={onClose ?? onDismiss}>
            <div
                class={backdrop}
                aria-hidden={hidden || undefined}
                onClick={(event) => {
                    if (onDismiss && event.target === event.currentTarget) onDismiss();
                }}
            >
                {children}
            </div>
        </OverlayBoundary>,
        document.body,
    );
}

/** Строка меню «⋯» в шапке окна: редкое действие. `danger` — красным, после черты. */
export interface SheetMenuItem {
    label: string;
    act: () => void;
    disabled?: boolean;
    danger?: boolean;
    /** The one shown now (the desk picked in «Мой стол ▾»): marked with a tick. */
    current?: boolean;
    /** When two labels may be the same (two projects of one name). */
    id?: string;
}

/** Вкладка окна: «Обзор · Доступ · Настройки · Версии». */
export interface SheetTab<T extends string = string> {
    id: T;
    label: string;
}

interface Props<T extends string = string> {
    title: string;
    /** Строка под заголовком: откуда, что с ним. Короткая; состояние лучше метками (`meta`). */
    about?: string;
    /** Метки под заголовком: состояние с точкой, откуда, версия. */
    meta?: ComponentChildren;
    /** Значок слева от заголовка: значок приложения или круг узла, который открыл окно. */
    icon?: ComponentChildren;
    onClose: () => void;
    children: ComponentChildren;
    /**
     * Нижняя полоса — только когда есть дело: «Есть изменения · Отменить · Сохранить» (SaveBar), «Установить», шаг
     * мастера. Главная кнопка одна, справа, тёмная. «Готово» и «Закрыть» сюда не ставят: окно закрывают крестик, Esc и
     * нажатие мимо.
     */
    footer?: ComponentChildren;
    /** Редкие действия за «⋯» в шапке: перезагрузить, версии, своя копия. */
    menu?: SheetMenuItem[];
    /** Вкладки под шапкой; содержимое выбранной — в `children`. */
    tabs?: Array<SheetTab<T>>;
    tab?: T;
    onTab?: (id: T) => void;
    /** false — не закрывать нажатием мимо и Esc, без крестика: мастер с записью закрывают его собственные кнопки. */
    dismissable?: boolean;
    /** Слой: окно (по умолчанию) или вопрос ask(), который встаёт над всем. */
    layer?: Layer;
    /** Вид: обычное окно (посередине, на телефоне — лист снизу) или маленькое окно для вопроса. */
    shape?: 'window' | 'dialog';
    /** A wide window (760 points): a code editor, a table. */
    wide?: boolean;
    /** A window of its own the size of the screen, as «Настройки» (owner 18.12): the cube with «Мои» and «Каталог». */
    big?: boolean;
    /** What a window opened from this one calls it in its way back («‹ Каталог»); without it, the title. */
    place?: string;
}

/** «⋯» в шапке окна и в строке списка: меню редких действий; закрывается нажатием мимо и Esc (Esc не закрывает окно). */
export function MoreMenu({ title, items, face, faceLabel }: { title: string; items: SheetMenuItem[]; face?: ComponentChildren; faceLabel?: string }) {
    const [open, setOpen] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (!open) return;
        const away = (event: PointerEvent) => {
            if (!box.current?.contains(event.target as Node)) setOpen(false);
        };
        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape') return;
            event.preventDefault();
            setOpen(false);
        };
        window.addEventListener('pointerdown', away, true);
        window.addEventListener('keydown', key, true);
        return () => {
            window.removeEventListener('pointerdown', away, true);
            window.removeEventListener('keydown', key, true);
        };
    }, [open]);
    if (items.length === 0) return null;
    const calm = items.filter((item) => !item.danger);
    const danger = items.filter((item) => item.danger);
    const row = (item: SheetMenuItem) => (
        <button
            key={item.id ?? item.label}
            type="button"
            role="menuitem"
            class={`k-menu-item${item.danger ? ' is-danger' : ''}${item.current ? ' is-current' : ''}`}
            aria-current={item.current ? 'true' : undefined}
            disabled={item.disabled}
            onClick={() => {
                setOpen(false);
                item.act();
            }}
        >
            <span class="k-menu-words">{item.label}</span>
            {item.current && <KCheck size={16} />}
        </button>
    );
    return (
        <div class="k-menu-box" ref={box}>
            {/* `face`: the menu opens from its own words (a project's name in the top bar), not from «⋯». */}
            <button
                type="button"
                class={face ? 'k-menu-face' : 'k-icon-btn'}
                aria-label={face ? (faceLabel ?? title) : tr.ui.moreOf(title)}
                aria-haspopup="menu"
                aria-expanded={open}
                onClick={() => setOpen(!open)}
            >
                {face ?? <KDots size={18} />}
            </button>
            {open && (
                <div class="k-menu" role="menu" aria-label={tr.ui.moreOf(title)}>
                    {calm.map(row)}
                    {danger.length > 0 && calm.length > 0 && <span class="k-menu-line" aria-hidden="true" />}
                    {danger.map(row)}
                </div>
            )}
        </div>
    );
}

/**
 * Окно пульта — одна анатомия на все (доски `PcWindow`, `PcWindowBack`, `PcAsk`, `PhWindow`): шапка (значок, имя,
 * метки, «⋯», крестик), вкладки, прокручиваемое тело, нижняя полоса только когда есть дело. На экране шире 760 точек
 * — окно посередине; на телефоне — лист снизу с ручкой. Окно из окна встаёт на его место с «‹ Назад». Вопрос ask() —
 * маленькое окно посередине (`shape: 'dialog'`). Нажатие мимо, Esc и крестик закрывают.
 */
export function Sheet<T extends string = string>({
    title,
    about,
    meta,
    icon,
    onClose,
    children,
    footer,
    menu,
    tabs,
    tab,
    onTab,
    dismissable = true,
    layer = 'sheet',
    shape = 'window',
    wide,
    big,
    place,
}: Props<T>) {
    const panel = useRef<HTMLElement>(null);
    const labelId = useUid();
    useDialogFocus(panel, dismissable ? onClose : () => undefined);
    const dialog = shape === 'dialog';
    const stacked = useStacked(!dialog && layer === 'sheet', place ?? title, onClose);

    if (dialog)
        return (
            <Overlay layer={layer} onDismiss={dismissable ? onClose : undefined} onClose={onClose}>
                <section ref={panel} role="alertdialog" aria-modal="true" aria-labelledby={labelId} class="k-win is-dialog">
                    <h2 id={labelId} class="k-confirm-title">
                        {title}
                    </h2>
                    {about && <p class="k-confirm-text">{about}</p>}
                    {children}
                    {footer && <div class="k-confirm-actions">{footer}</div>}
                </section>
            </Overlay>
        );

    return (
        <Overlay layer={layer} hidden={stacked.hidden} onDismiss={dismissable ? onClose : undefined} onClose={onClose}>
            <section ref={panel} role="dialog" aria-modal="true" aria-labelledby={labelId} class={`k-win${wide ? ' is-wide' : ''}${big ? ' is-big' : ''}`}>
                <span class="k-win-grabber" aria-hidden="true" />
                <header class={`k-win-head${stacked.below ? ' is-back' : ''}`}>
                    {stacked.below ? (
                        <button type="button" class="k-back" aria-label={tr.kit.backTo(stacked.below)} onClick={onClose}>
                            <IconChevronLeft size={18} />
                            <span>{stacked.below}</span>
                        </button>
                    ) : (
                        icon && <span class="k-win-icon">{icon}</span>
                    )}
                    <div class="k-win-head-main">
                        <h2 id={labelId} class="k-win-title">
                            {title}
                        </h2>
                        {about && <span class="k-win-about">{about}</span>}
                        {meta && <div class="k-win-meta">{meta}</div>}
                    </div>
                    {(menu?.length || dismissable) && (
                        <div class="k-win-tools">
                            {menu && <MoreMenu title={title} items={menu} />}
                            {dismissable && (
                                <button type="button" class="k-icon-btn" aria-label={tr.ui.close} onClick={stacked.below ? stacked.closeAll : onClose}>
                                    <IconClose size={18} />
                                </button>
                            )}
                        </div>
                    )}
                </header>
                {tabs && tabs.length > 1 && (
                    <div class="k-win-tabs">
                        <Segments<T> fill={!big} label={title} value={tab ?? tabs[0].id} onChange={(id) => onTab?.(id)} items={tabs.map((entry) => ({ id: entry.id, label: entry.label }))} />
                    </div>
                )}
                <div class="k-win-body">{children}</div>
                {footer && <div class="k-win-foot">{footer}</div>}
            </section>
        </Overlay>
    );
}

/**
 * Нижняя полоса окна с несохранённым: «Есть изменения · Отменить · Сохранить». Переключатели и выбор срабатывают
 * сразу и сюда не попадают; ждёт кнопки только текст. Ничего не изменили — полосы нет (`dirty: false` → null).
 */
export function SaveBar({
    dirty,
    busy = false,
    what,
    saveLabel = tr.ui.save,
    canSave = true,
    onRevert,
    onSave,
}: {
    dirty: boolean;
    busy?: boolean;
    /** Что изменилось, коротко: «новый токен». Без него — «Есть изменения». */
    what?: string;
    saveLabel?: string;
    canSave?: boolean;
    onRevert?: () => void;
    onSave: () => void;
}) {
    if (!dirty && !busy) return null;
    return (
        <>
            <span class="k-win-dirty">{what ?? tr.ui.unsaved}</span>
            {onRevert && (
                <button type="button" class="k-btn" disabled={busy} onClick={onRevert}>
                    {tr.ui.revert}
                </button>
            )}
            <button type="button" class="k-btn k-btn-dark" disabled={busy || !canSave} aria-busy={busy || undefined} onClick={onSave}>
                {busy && <span class="k-spinner" aria-hidden="true" />}
                {busy ? tr.ui.saving : saveLabel}
            </button>
        </>
    );
}

/** Раздел окна: подпись сверху (и короткая справа), содержимое — строками в одной рамке (`group`) или как есть. */
export function WinSection({ title, aside, group = false, children }: { title?: string; aside?: ComponentChildren; group?: boolean; children: ComponentChildren }) {
    return (
        <section class="k-section">
            {(title || aside) && (
                <div class="k-section-head">
                    {title && <h3 class="k-section-title">{title}</h3>}
                    {aside && <span class="k-section-aside">{aside}</span>}
                </div>
            )}
            {group ? <div class="k-group">{children}</div> : children}
        </section>
    );
}

/** Строка в рамке раздела: значок, имя и подпись слева, управление справа. */
export function WinRow({ icon, title, sub, children }: { icon?: ComponentChildren; title: ComponentChildren; sub?: ComponentChildren; children?: ComponentChildren }) {
    return (
        <div class="k-row">
            {icon && <span class="k-tile">{icon}</span>}
            <div class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </div>
            {children}
        </div>
    );
}

/** Место под данными, пока они идут: серые строки той же высоты, что и настоящие, — пришло, ничего не сдвинулось. */
export function SkeletonRows({ rows = 3, icon = false, label = tr.ui.loading }: { rows?: number; icon?: boolean; label?: string }) {
    return (
        <div class="k-group" role="status" aria-label={label} aria-busy="true">
            {Array.from({ length: rows }, (_, at) => (
                <div key={at} class="k-row" aria-hidden="true">
                    {icon && <span class="k-skel is-tile" />}
                    <div class="k-row-main">
                        <span class="k-skel is-line" style={{ width: `${[46, 34, 52, 40][at % 4]}%` }} />
                        <span class="k-skel is-thin" style={{ width: `${[68, 58, 74, 62][at % 4]}%` }} />
                    </div>
                </div>
            ))}
        </div>
    );
}

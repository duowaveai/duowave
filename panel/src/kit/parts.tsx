// The parts of the one interface (docs/plans/one-interface.md, stage 1): buttons, switches, rows, groups, fields and
// the other small pieces every screen is laid out with. Each is drawn as on the canvas boards; the styles are in
// kit.css under the prefix `k-`. A screen never adds its own look to these: a new look means a new part here.

import type { ComponentChildren, JSX } from 'preact';

import { KCheck, KChevron, KClose, KSearch, type KIcon } from './icons';
import { useUid } from './uid';

type ButtonAttrs = Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, 'icon' | 'size' | 'label'>;

export type ButtonKind = 'plain' | 'dark' | 'outline' | 'danger' | 'ghost' | 'accent';

/**
 * Button, 44 points tall. `dark` is the main action of a screen or a window (one per place), `plain` the usual one,
 * `outline` a quiet third, `danger` the red one of a confirm. `accent`, the theme's colour, is the microphone's and
 * «Обновить» when a new version waits (owner 19.12): nothing else asks with it.
 */
export function Button({
    kind = 'plain',
    size,
    wide,
    busy,
    icon,
    href,
    target,
    children,
    class: cls,
    disabled,
    type = 'button',
    ...rest
}: ButtonAttrs & {
    kind?: ButtonKind;
    size?: 'sm';
    wide?: boolean;
    busy?: boolean;
    icon?: ComponentChildren;
    href?: string;
    target?: string;
    children?: ComponentChildren;
}) {
    const classes = ['k-btn', kind !== 'plain' && `k-btn-${kind}`, size === 'sm' && 'k-btn-sm', wide && 'k-btn-wide', cls]
        .filter(Boolean)
        .join(' ');
    const inner = (
        <>
            {busy ? <span class="k-spinner" aria-hidden="true" /> : icon}
            {children}
        </>
    );
    if (href)
        return (
            <a class={classes} href={href} target={target} rel={target === '_blank' ? 'noopener noreferrer' : undefined} aria-disabled={disabled || undefined}>
                {inner}
            </a>
        );
    return (
        <button {...rest} type={type as 'button'} class={classes} disabled={disabled || busy} aria-busy={busy || undefined}>
            {inner}
        </button>
    );
}

/** Round button with an icon only: search, account, close, «⋯». The label is read by screen readers and shown as a hint. */
export function IconButton({
    label,
    icon: Icon,
    kind = 'chip',
    size = 18,
    badge,
    class: cls,
    title,
    type = 'button',
    ...rest
}: ButtonAttrs & { label: string; icon: KIcon; kind?: 'chip' | 'plain' | 'dark'; size?: number; badge?: ComponentChildren }) {
    return (
        <button
            {...rest}
            type={type as 'button'}
            aria-label={label}
            title={title ?? label}
            class={`k-icon-btn${kind === 'plain' ? ' is-plain' : kind === 'dark' ? ' is-dark' : ''}${cls ? ` ${cls}` : ''}`}
        >
            <Icon size={size} />
            {badge}
        </button>
    );
}

/** On and off switch. The change happens at once, without a save button. */
export function Toggle({
    checked,
    onChange,
    label,
    disabled,
    busy,
    autofocus,
}: {
    checked: boolean;
    onChange: (next: boolean) => void;
    label: string;
    disabled?: boolean;
    busy?: boolean;
    /** The window it stands in opens with the focus here (ui/sheet.tsx `useDialogFocus`). */
    autofocus?: boolean;
}) {
    return (
        <button
            type="button"
            role="switch"
            class="k-toggle"
            aria-checked={checked}
            aria-label={label}
            aria-busy={busy || undefined}
            data-autofocus={autofocus || undefined}
            disabled={disabled || busy}
            onClick={() => onChange(!checked)}
        >
            <span class="k-toggle-track" aria-hidden="true">
                <span class="k-toggle-knob" />
            </span>
        </button>
    );
}

export interface SegmentItem<T extends string> {
    id: T;
    label: ComponentChildren;
    /** Read by screen readers instead of `label` when the label is not plain text. */
    aria?: string;
    /** The hint on pointing: the name of a tab drawn as an icon. */
    hint?: string;
    badge?: ComponentChildren;
    disabled?: boolean;
}

/**
 * Segments: «Стол · Список · Каталог», «Работы · Доступ · История · Персонаж», «Подключено · Доступно». `fill`
 * stretches them to the width of the place (the character's panel), `sm` is the 36-point row next to a search.
 */
export function Segments<T extends string>({
    items,
    value,
    onChange,
    label,
    fill,
    size,
    role = 'tablist',
}: {
    items: Array<SegmentItem<T>>;
    value: T;
    onChange: (id: T) => void;
    label: string;
    fill?: boolean;
    size?: 'sm';
    role?: 'tablist' | 'group';
}) {
    const tabs = role === 'tablist';
    const step = (event: KeyboardEvent, at: number) => {
        const next = event.key === 'ArrowRight' ? at + 1 : event.key === 'ArrowLeft' ? at - 1 : null;
        if (next === null) return;
        event.preventDefault();
        const entry = items[(next + items.length) % items.length];
        onChange(entry.id);
        (event.currentTarget as HTMLElement).parentElement?.querySelector<HTMLButtonElement>(`[data-seg="${entry.id}"]`)?.focus();
    };
    return (
        <div class={`k-seg${fill ? ' is-fill' : ''}${size === 'sm' ? ' is-sm' : ''}`} role={role} aria-label={label}>
            {items.map((item, at) => {
                const on = item.id === value;
                return (
                    <button
                        key={item.id}
                        type="button"
                        data-seg={item.id}
                        class={`k-seg-item${on ? ' is-on' : ''}`}
                        role={tabs ? 'tab' : undefined}
                        aria-selected={tabs ? on : undefined}
                        aria-pressed={tabs ? undefined : on}
                        aria-label={item.aria}
                        title={item.hint}
                        tabIndex={tabs ? (on ? 0 : -1) : undefined}
                        disabled={item.disabled}
                        onClick={() => onChange(item.id)}
                        onKeyDown={tabs ? (event) => step(event, at) : undefined}
                    >
                        {item.label}
                        {item.badge}
                    </button>
                );
            })}
        </div>
    );
}

export type Tone = 'ok' | 'warn' | 'danger' | 'off' | 'run';

/** The dot of a state: works (green), waits (amber), broken (red), off (stone), runs (blinking green). */
export function StatusDot({ tone = 'off' }: { tone?: Tone }) {
    return <span class={`k-dot is-${tone}`} aria-hidden="true" />;
}

/** A state in words with its dot: «работает», «на связи», «выключено». */
export function State({ tone = 'off', children }: { tone?: Tone; children: ComponentChildren }) {
    return (
        <span class="k-state">
            <StatusDot tone={tone} />
            {children}
        </span>
    );
}

/**
 * Small dark count or dot on an icon or a dock cell. `accent` fills it with the theme's colour (a dot that asks to be
 * updated), `ring` draws only its edge in that colour (how many apps have an update, owner 19.12).
 */
export function Badge({ count, dot, label, corner, accent }: { count?: number; dot?: boolean; label?: string; corner?: boolean; accent?: boolean | 'ring' }) {
    if (!dot && !count) return null;
    return (
        <span class={`k-badge${dot ? ' is-dot' : ''}${corner ? ' is-corner' : ''}${accent === 'ring' ? ' is-ring' : accent ? ' is-accent' : ''}`} role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : 'true'}>
            {dot ? null : count! > 99 ? '99+' : count}
        </span>
    );
}

/** A label that is not a button: «виджет», «сделано вами», «новое». `here`: the one the person is at, in the page's ink. */
export function Chip({ tone, children }: { tone?: 'ok' | 'warn' | 'outline' | 'here'; children: ComponentChildren }) {
    return <span class={`k-chip${tone ? ` is-${tone}` : ''}`}>{children}</span>;
}

/**
 * A chip one presses: a ready manner, a voice, a filter. A chosen one has a dark ring; a chosen filter (`filter`) is
 * dark itself.
 */
export function ChipButton({
    selected,
    onClick,
    icon,
    filter,
    disabled,
    children,
    label,
    hint,
}: {
    selected?: boolean;
    onClick: () => void;
    icon?: ComponentChildren;
    filter?: boolean;
    disabled?: boolean;
    children: ComponentChildren;
    label?: string;
    /** What a press does, on hover. */
    hint?: string;
}) {
    return (
        <button
            type="button"
            class={`k-chip-btn${icon ? ' has-icon' : ''}${filter ? ' is-filter' : ''}`}
            aria-pressed={selected ?? false}
            aria-label={label}
            title={hint}
            disabled={disabled}
            onClick={onClick}
        >
            {icon}
            {children}
        </button>
    );
}

/** Row of chips. */
export function Chips({ children, label }: { children: ComponentChildren; label?: string }) {
    return (
        <div class="k-chips" role={label ? 'group' : undefined} aria-label={label}>
            {children}
        </div>
    );
}

/** A card one picks from a few: a character, a way to run. The chosen one has a dark ring. */
export function ChoiceCard({
    selected,
    onClick,
    title,
    sub,
    children,
    disabled,
}: {
    selected?: boolean;
    onClick: () => void;
    title: ComponentChildren;
    sub?: ComponentChildren;
    children?: ComponentChildren;
    disabled?: boolean;
}) {
    return (
        <button type="button" class="k-choice" aria-pressed={selected ?? false} disabled={disabled} onClick={onClick}>
            {children}
            <span class="k-choice-t">{title}</span>
            {sub && <span class="k-choice-s">{sub}</span>}
        </button>
    );
}

export function Choices({ children, label }: { children: ComponentChildren; label?: string }) {
    return (
        <div class="k-choices" role={label ? 'group' : undefined} aria-label={label}>
            {children}
        </div>
    );
}

/** Square place for an icon in a row (32 points), a big one (44) or a round one (the window's head). */
export function Tile({ children, size, round }: { children: ComponentChildren; size?: 'lg'; round?: boolean }) {
    return (
        <span class={`k-tile${size === 'lg' ? ' is-lg' : ''}${round ? ' is-round' : ''}`} aria-hidden="true">
            {children}
        </span>
    );
}

/** Progress: a share from 0 to 100, or `busy` when the share is unknown. */
export function Progress({ value, busy, label }: { value?: number; busy?: boolean; label: string }) {
    const now = value === undefined ? undefined : Math.max(0, Math.min(100, Math.round(value)));
    return (
        <div
            class={`k-progress${busy || now === undefined ? ' is-busy' : ''}`}
            role="progressbar"
            aria-label={label}
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={busy ? undefined : now}
        >
            <div class="k-progress-fill" style={busy || now === undefined ? undefined : { width: `${now}%` }} />
        </div>
    );
}

/** Round search field with a magnifier. */
export function SearchField({
    value,
    onInput,
    placeholder,
    label,
    autoFocus,
}: {
    value: string;
    onInput: (value: string) => void;
    placeholder: string;
    label?: string;
    autoFocus?: boolean;
}) {
    return (
        <label class="k-search">
            <KSearch size={16} />
            <input
                type="search"
                aria-label={label ?? placeholder}
                placeholder={placeholder}
                value={value}
                autoFocus={autoFocus}
                data-autofocus={autoFocus || undefined}
                onInput={(event) => onInput((event.currentTarget as HTMLInputElement).value)}
            />
        </label>
    );
}

/** A field with its caption above and a note or an error below. The control inside gets the caption as its name. */
export function Field({
    label,
    note,
    error,
    children,
    id,
}: {
    label: ComponentChildren;
    note?: ComponentChildren;
    error?: ComponentChildren;
    children: (id: string) => ComponentChildren;
    id?: string;
}) {
    const own = useUid();
    const field = id ?? own;
    return (
        <div class="k-field">
            <label class="k-field-label" for={field}>
                {label}
            </label>
            {children(field)}
            {error ? <p class="k-field-note is-error">{error}</p> : note ? <p class="k-field-note">{note}</p> : null}
        </div>
    );
}

/** Text input of the kit: 48 points, round 16, a dark ring on focus. */
export function Input({ mono, class: cls, ...rest }: JSX.InputHTMLAttributes<HTMLInputElement> & { mono?: boolean }) {
    return <input {...rest} class={`k-input${mono ? ' is-mono' : ''}${cls ? ` ${cls}` : ''}`} />;
}

export function TextArea({ class: cls, ...rest }: JSX.TextareaHTMLAttributes<HTMLTextAreaElement>) {
    return <textarea {...rest} class={`k-textarea${cls ? ` ${cls}` : ''}`} />;
}

export function Select({ class: cls, children, ...rest }: JSX.SelectHTMLAttributes<HTMLSelectElement>) {
    return (
        <select {...rest} class={`k-select${cls ? ` ${cls}` : ''}`}>
            {children}
        </select>
    );
}

/** Title of a page: big light heading, one line under it, and, if needed, buttons on the right. */
/** A page's big title and the line under it. `kicker`: a small line above the title, what a page with a name of its own
 * is (ScreenWave: «Управление экраном»). `where`: beside the title, where the page's settings work (kit/where.tsx) or
 * what a device is and how it is doing. */
export function PageHead({
    title,
    kicker,
    lead,
    end,
    id,
    where,
}: {
    title: ComponentChildren;
    kicker?: ComponentChildren;
    lead?: ComponentChildren;
    end?: ComponentChildren;
    id?: string;
    where?: ComponentChildren;
}) {
    const name = (
        <h1 class="k-h1" id={id}>
            {title}
        </h1>
    );
    const head = (
        <div class="k-page-head">
            {kicker && <p class="k-small">{kicker}</p>}
            {where ? (
                <div class="k-where-head">
                    {name}
                    {where}
                </div>
            ) : (
                name
            )}
            {lead && <p class="k-lead">{lead}</p>}
        </div>
    );
    if (!end) return head;
    return (
        <div class="k-page-head-row">
            {head}
            <div class="k-row-end">{end}</div>
        </div>
    );
}

/**
 * A part of a page: a small grey caption and the rows under it. `group` puts the children in one framed group. `where`:
 * the part says itself where it works (kit/where.tsx), so its caption is a heading, with the label beside it and `lead`
 * under them; `big`: such a heading without a label. `inner`: a part of such a part.
 */
export function Section({
    title,
    aside,
    group,
    children,
    label,
    where,
    lead,
    big = !!where || !!lead,
    inner = false,
}: {
    title?: ComponentChildren;
    aside?: ComponentChildren;
    group?: boolean;
    children: ComponentChildren;
    /** Name for screen readers when there is no caption. */
    label?: string;
    where?: ComponentChildren;
    lead?: ComponentChildren;
    big?: boolean;
    inner?: boolean;
}) {
    const id = useUid();
    const Heading = inner ? 'h3' : 'h2';
    return (
        <section class={`k-section${big ? ' is-big' : ''}`} aria-labelledby={title ? id : undefined} aria-label={title ? undefined : label}>
            {(title || aside) && (
                <div class="k-section-head">
                    {title && (
                        <Heading class={big ? 'k-section-big' : 'k-section-title'} id={id}>
                            {title}
                        </Heading>
                    )}
                    {where}
                    {lead && <p class="k-section-lead">{lead}</p>}
                    {aside && <span class="k-section-aside">{aside}</span>}
                </div>
            )}
            {group ? <RowGroup>{children}</RowGroup> : children}
        </section>
    );
}

/** Rows in one white frame with thin lines between them. */
export function RowGroup({ children, label }: { children: ComponentChildren; label?: string }) {
    return (
        <div class="k-group" role={label ? 'group' : undefined} aria-label={label}>
            {children}
        </div>
    );
}

interface RowProps {
    /** A 32-point tile with an icon, or any element (an app icon). */
    icon?: ComponentChildren;
    title: ComponentChildren;
    sub?: ComponentChildren;
    /** Grey words on the right: «работает», «подключено 3». */
    value?: ComponentChildren;
    /** Where a press leads, in grey words: «Обновления», «Разговор». On a narrow screen only the arrow stays. */
    to?: ComponentChildren;
    /** Controls on the right: a switch, a button. */
    end?: ComponentChildren;
    /** The row opens something: it becomes a button with a chevron. */
    onClick?: () => void;
    href?: string;
    chevron?: boolean;
    compact?: boolean;
    top?: boolean;
    label?: string;
    disabled?: boolean;
}

/** One row of a group: icon, title and a line under it, a value or controls on the right. */
export function Row({ icon, title, sub, value, to, end, onClick, href, chevron, compact, top, label, disabled }: RowProps) {
    const link = !!onClick || !!href;
    const body = (
        <>
            {icon}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </span>
            {value !== undefined && value !== null && value !== false && <span class="k-row-value">{value}</span>}
            {to && <span class="k-row-value k-row-to">{to}</span>}
            {end && <span class="k-row-end">{end}</span>}
            {link && chevron !== false && <KChevron size={16} class="k-row-chev" />}
        </>
    );
    const cls = `k-row${link ? ' k-row-link' : ''}${compact ? ' is-compact' : ''}${top ? ' is-top' : ''}`;
    if (href)
        return (
            <a class={cls} href={href} aria-label={label}>
                {body}
            </a>
        );
    if (onClick)
        return (
            <button type="button" class={cls} aria-label={label} disabled={disabled} onClick={onClick}>
                {body}
            </button>
        );
    return <div class={cls}>{body}</div>;
}

/** A red row at the end of a page or a window: «Отключить Telegram», «Удалить агента». `sub`: what stays after it. */
export function DangerRow({ children, sub, onClick, disabled }: { children: ComponentChildren; sub?: ComponentChildren; onClick: () => void; disabled?: boolean }) {
    return (
        <button type="button" class="k-row-danger" disabled={disabled} onClick={onClick}>
            {sub ? (
                <span class="k-row-main">
                    <span>{children}</span>
                    <span class="k-row-s">{sub}</span>
                </span>
            ) : (
                children
            )}
        </button>
    );
}

/** A quiet note on a page: grey card with words, or amber when something needs a look. */
export function Note({ tone, icon, children }: { tone?: 'warn' | 'danger'; icon?: ComponentChildren; children: ComponentChildren }) {
    return (
        <div class={`k-note${tone ? ` is-${tone}` : ''}`} role={tone ? 'status' : undefined}>
            {icon}
            <div>{children}</div>
        </div>
    );
}

/** Nothing here yet: one line and one button (the plan: empty states take the page shape). */
export function Empty({ title, text, action }: { title: ComponentChildren; text?: ComponentChildren; action?: ComponentChildren }) {
    return (
        <div class="k-empty">
            <span class="k-h3">{title}</span>
            {text && <p class="k-sub">{text}</p>}
            {action}
        </div>
    );
}

/** Grey rows of the same height while the data comes: when it comes, nothing moves. */
export function SkeletonRows({ rows = 3, icon, label }: { rows?: number; icon?: boolean; label: string }) {
    return (
        <div class="k-group" role="status" aria-label={label} aria-busy="true">
            {Array.from({ length: rows }, (_, at) => (
                <div key={at} class="k-row" aria-hidden="true">
                    {icon && <span class="k-skel is-tile" />}
                    <span class="k-row-main">
                        <span class="k-skel is-line" style={{ width: `${[46, 34, 52, 40][at % 4]}%` }} />
                        <span class="k-skel is-thin" style={{ width: `${[68, 58, 74, 62][at % 4]}%` }} />
                    </span>
                </div>
            ))}
        </div>
    );
}

/** A card of the chat: a work, a question, a widget, a key, an agent's result. */
export function Card({ children, raised, label, class: cls }: { children: ComponentChildren; raised?: boolean; label?: string; class?: string }) {
    return (
        <article class={`k-card${raised ? ' is-raised' : ''}${cls ? ` ${cls}` : ''}`} aria-label={label}>
            {children}
        </article>
    );
}

/** Head of a card: the title with a line under it, and things on the right (time, a button). */
export function CardHead({ title, sub, end }: { title: ComponentChildren; sub?: ComponentChildren; end?: ComponentChildren }) {
    return (
        <div class="k-card-head">
            <div class="k-card-title">
                <h2 class="k-h3">{title}</h2>
                {sub && <span class="k-sub">{sub}</span>}
            </div>
            {end}
        </div>
    );
}

export function CardActions({ children }: { children: ComponentChildren }) {
    return <div class="k-card-actions">{children}</div>;
}

/** The dotted ground of the desk, small: where a widget stands inside a card. */
export function Stage({ children }: { children: ComponentChildren }) {
    return <div class="k-stage">{children}</div>;
}

/** A key on the keyboard: ⌥, Пробел. */
export function Kbd({ children }: { children: ComponentChildren }) {
    return <kbd class="k-kbd">{children}</kbd>;
}

/**
 * A line over a place that asks for a look: a new version, the home network closed, a speaker waits for its setup.
 * The icon in a tile, the title with one line under it, the actions on the right, and «×» when it may be hidden.
 */
export function Banner({
    icon,
    title,
    text,
    actions,
    onHide,
    hideLabel,
    tone,
    label,
    role,
    short,
}: {
    icon?: ComponentChildren;
    title: ComponentChildren;
    text?: ComponentChildren;
    actions?: ComponentChildren;
    onHide?: () => void;
    hideLabel?: string;
    tone?: 'warn' | 'danger';
    label?: string;
    role?: 'status' | 'alert';
    /** On a phone: one line, this short title, no picture and no text under it (owner 19.12). */
    short?: ComponentChildren;
}) {
    return (
        <section class={`k-banner${tone ? ` is-${tone}` : ''}${short ? ' has-short' : ''}`} aria-label={label} role={role}>
            {icon && <Tile>{icon}</Tile>}
            <div class="k-row-main">
                <span class="k-row-t">{title}</span>
                {short && <span class="k-row-t k-banner-short">{short}</span>}
                {text && <span class="k-row-s">{text}</span>}
            </div>
            {(actions || onHide) && (
                // «×» goes with the buttons: where the banner is narrow, it never stands on a line of its own.
                <div class="k-row-end">
                    {actions}
                    {onHide && (
                        <button type="button" class="k-icon-btn is-plain" aria-label={hideLabel} title={hideLabel} onClick={onHide}>
                            <KClose size={16} />
                        </button>
                    )}
                </div>
            )}
        </section>
    );
}

/** One entry of a work's plan as the kit draws it (docs/plans/projects-board.md §1). */
export interface PlanItem {
    text: string;
    state: 'pending' | 'working' | 'done' | 'skipped';
    /** The person's words put it there (docs/plans/continuous-talk-b9.md, step 4). */
    yours?: boolean;
}

/**
 * A work's plan: its entries in order, each with its mark: done (a tick), working (a ring that turns, «идёт…» at the
 * right), pending (a thin ring), skipped (a dashed ring, struck out, «пропущено»). `waits` is the entry the work's
 * question holds: its row on the amber tint, and `under` (the question's sheet) under its words. The entries are the
 * agent's words: plain text, never a person's to tick; one the person's words put there has «от вас» after its words
 * (`words.yours`). The look: kit.css, «A work's plan».
 */
export function Plan({
    entries,
    waits,
    under,
    words,
    label,
}: {
    entries: PlanItem[];
    waits?: number;
    under?: ComponentChildren;
    words: { working: string; waits: string; skipped: string; yours?: string };
    label: string;
}) {
    return (
        <ol class="k-plan" aria-label={label}>
            {entries.map((entry, at) => {
                const held = waits === at;
                const state = held ? 'waits' : entry.state;
                const side = held ? null : entry.state === 'working' ? words.working : entry.state === 'skipped' ? words.skipped : null;
                return (
                    <li key={`${at}:${entry.text}`} class={`k-plan-entry is-${state}`}>
                        <span class="k-plan-mark" aria-hidden="true">
                            {state === 'done' && <KCheck size={12} />}
                        </span>
                        <span class="k-plan-text">
                            {entry.text}
                            {entry.yours && words.yours && <span class="k-plan-yours">{words.yours}</span>}
                            {held && <span class="k-hide">{`, ${words.waits}`}</span>}
                        </span>
                        {side && <span class="k-plan-side">{side}</span>}
                        {held && under && <div class="k-plan-under">{under}</div>}
                    </li>
                );
            })}
        </ol>
    );
}

/**
 * Who leads, as a round mark (docs/plans/projects-board.md §7): an agent's or a system's first letter on the accent, a
 * person's initial on stone. `away` dims it.
 */
export function Avatar({ title, kind, size = 28, away }: { title: string; kind: 'agent' | 'system' | 'person'; size?: number; away?: boolean }) {
    const letter = title.trim().charAt(0).toUpperCase() || '·';
    return (
        <span class={`k-avatar is-${kind}${away ? ' is-away' : ''}`} style={{ width: `${size}px`, height: `${size}px`, fontSize: `${Math.round(size * 0.45)}px` }} aria-hidden="true">
            {letter}
        </span>
    );
}

/**
 * A small view of a thing a work made (R1): a picture or a document's first page when one is given, else the kind's
 * icon with its word under it («PDF», «TS»), else the word alone.
 */
export function Thumb({ url, word, icon, size = 48 }: { url?: string | null; word?: string | null; icon?: ComponentChildren; size?: number }) {
    return (
        <span class={`k-thumb${url ? ' is-pic' : icon ? ' is-icon' : ''}`} style={{ width: `${size}px`, height: `${size}px` }} aria-hidden="true">
            {url ? (
                <img src={url} alt="" />
            ) : icon ? (
                <>
                    {icon}
                    {word && <b class="k-thumb-tag">{word}</b>}
                </>
            ) : word ? (
                <b>{word}</b>
            ) : null}
        </span>
    );
}

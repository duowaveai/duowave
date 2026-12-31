// The frame of the one interface (docs/plans/one-interface.md, stages 1 and 2): the character's face on top, the top
// bar, the dock with the microphone, the conversation line, the settings frame and the side panel. Drawn as on the
// boards `Main`, `Settings`, `PcFace` and `PcDesk`.

import type { ComponentChildren, ComponentType, JSX, RefObject, VNode } from 'preact';
import { createPortal } from 'preact/compat';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { Overlay, useDialogFocus } from '../ui/sheet';
import { KBackIcon, KChevron, KMic, KMicOff } from './icons';
import { Badge } from './parts';

/**
 * The DiVi mark: lime body and two eyes, drawn as the logo (logo/divi-open.svg, `ui/duowave.tsx`, DESIGN.md): the eyes
 * are the logo's capsules, 33.6 wide on the 256 canvas. `live` blinks now and then, `listening` breathes.
 */
export function Mark({ size = 44, live, listening, title }: { size?: number; live?: boolean; listening?: boolean; title?: string }) {
    return (
        <svg
            class={`k-mark${live ? ' is-live' : ''}${listening ? ' is-listening' : ''}`}
            width={size}
            height={size}
            viewBox="0 0 256 256"
            role={title ? 'img' : undefined}
            aria-label={title}
            aria-hidden={title ? undefined : 'true'}
        >
            <path class="k-mark-body" d="M116 40H140A68 68 0 0 1 208 108V148A68 68 0 0 1 140 216H116A68 68 0 0 1 48 148V108A68 68 0 0 1 116 40Z" />
            <path class="k-mark-eyes" d="M81.2 110A16.8 16.8 0 0 1 114.8 110V138A16.8 16.8 0 0 1 81.2 138ZM141.2 110A16.8 16.8 0 0 1 174.8 110V138A16.8 16.8 0 0 1 141.2 138Z" />
        </svg>
    );
}

/**
 * The character on top: face, name, and a pill that says how many things wait for the person and how many run. A tap
 * on the face opens the character's panel. With `onLine` the pill is a button of its own (docs/plans/landing-chat-tasks.md,
 * §9): one work going says its `step` with a turning mark, and a tap goes to the work's row or the waiting sheet.
 */
export function Face({
    name,
    waiting,
    running,
    open,
    listening,
    onClick,
    calm,
    icon,
    step,
    onLine,
}: {
    name: string;
    waiting: number;
    running: number;
    open?: boolean;
    listening?: boolean;
    onClick: () => void;
    /** What the pill says when nothing waits and nothing runs: «Слушаю», «Готов». */
    calm?: string;
    /** The character's own mark in place of DiVi's (face/mark.tsx). */
    icon?: ComponentChildren;
    /** The step of the one work that goes, cut already: shown while nothing waits and one work runs. */
    step?: string;
    /** A tap on the pill. It is named by what it says. */
    onLine?: () => void;
}) {
    const t = tr.kit;
    const said = t.faceLabel(name, waiting, running);
    const busy = waiting > 0 || running > 0;
    const stepShown = !!step && waiting === 0 && running === 1;
    const words = busy ? (
        stepShown ? (
            <>
                <span class="k-face-turn" aria-hidden="true" />
                <span class="k-face-step">{step}</span>
            </>
        ) : (
            <>
                {waiting > 0 && (
                    <>
                        <Badge count={waiting} label={`${waiting}`} />
                        <span class="k-face-wait">{t.waitingWord(waiting)}</span>
                    </>
                )}
                {waiting > 0 && running > 0 && <span class="k-face-sep" />}
                {running > 0 && <span class="k-face-run">{t.runningWords(running)}</span>}
            </>
        )
    ) : null;
    const pill =
        busy && onLine ? (
            <button type="button" class="k-face-line is-button" onClick={onLine}>
                {words}
            </button>
        ) : busy ? (
            // A tap on the pill without its own way opens the panel, as the face does; the face's button says it all.
            <span class="k-face-line" aria-hidden="true" onClick={onClick}>
                {words}
            </span>
        ) : calm ? (
            <span class="k-face-line is-calm" aria-hidden="true" onClick={onClick}>
                {calm}
            </span>
        ) : (
            // Nothing to say: the pill's place stays empty, so the mark and the name do not jump when it comes.
            <span class="k-face-line is-empty" aria-hidden="true" />
        );
    return (
        <span class="k-face-wrap">
            <button type="button" class="k-face" aria-label={said} aria-expanded={open ?? false} onClick={onClick}>
                {icon ?? <Mark size={32} live listening={listening} />}
                <span class="k-face-name">{name}</span>
            </button>
            {pill}
        </span>
    );
}

// The left of the top bar may be lent to a page (docs/plans/projects-board-look.md, «The head»): an open project's
// name and its small buttons stand there in place of the place's name, and the talk under it gains the head's room
// (owner 11.12, variant Б). One shell lends its bar; a page takes it with `OnTopBar` while it is shown.
const lent = { place: null as HTMLElement | null, end: null as HTMLElement | null, takers: 0, seen: new Set<() => void>() };

function tellLent() {
    for (const told of lent.seen) told();
}

/** The shell's bar gives its left's place; one function for good, so a new render does not give it again. */
function placeLent(element: HTMLDivElement | null) {
    if (lent.place === element) return;
    lent.place = element;
    tellLent();
}

/** The bar's right, before its own buttons: a page's button stands there (a project's «План и результаты»). */
function endLent(element: HTMLDivElement | null) {
    if (lent.end === element) return;
    lent.end = element;
    tellLent();
}

function useLent() {
    const [, tick] = useState(0);
    useEffect(() => {
        const told = () => tick((n) => n + 1);
        lent.seen.add(told);
        return () => void lent.seen.delete(told);
    }, []);
    return lent;
}

/** A page's own head in the top bar's left, in place of the place's name; on a phone the bar has no room for it. */
export function OnTopBar({ children }: { children: ComponentChildren }) {
    const { place } = useLent();
    useLayoutEffect(() => {
        lent.takers += 1;
        tellLent();
        return () => {
            lent.takers -= 1;
            tellLent();
        };
    }, []);
    return place ? createPortal(children as VNode, place) : null;
}

/** A page's own button at the right of the top bar, before the cube and the person (docs/plans/simpler-hub.md, decision 5). */
export function OnTopBarEnd({ children }: { children: ComponentChildren }) {
    const { end } = useLent();
    return end ? createPortal(children as VNode, end) : null;
}

/**
 * Top bar: the place on the left (its name or a switch), the face in the centre, search and account on the right.
 * `lend`: the shell's own bar, whose left a page may take (`OnTopBar`).
 */
export function TopBar({ start, center, end, lend }: { start?: ComponentChildren; center?: ComponentChildren; end?: ComponentChildren; lend?: boolean }) {
    const { takers } = useLent();
    return (
        <header class="k-top">
            <div class={`k-top-start${lend && takers > 0 ? ' is-lent' : ''}`}>
                {start}
                {lend && <div class="k-top-lent" ref={placeLent} />}
            </div>
            <div class="k-top-mid">{center}</div>
            <div class="k-top-end">
                {lend && <div class="k-top-lent-end" ref={endLent} />}
                {end}
            </div>
        </header>
    );
}

/** The name of the place on the left of the top bar; it gives way while a page's head stands there. */
export function TopTitle({ children }: { children: ComponentChildren }) {
    const { takers } = useLent();
    return takers > 0 ? null : <h1 class="k-top-title">{children}</h1>;
}

export interface DockItem {
    id: string;
    title: string;
    icon: ComponentType<{ size?: number }>;
    current?: boolean;
    /** A count (updates of the apps) or a dot (a new version, a voice waits). */
    count?: number;
    dot?: boolean;
    badgeLabel?: string;
    /** The whole name where the title may be short or cut: an app's (docs/plans/app-places.md). */
    full?: string;
    /** Drawn instead of the icon: an app's own picture. */
    picture?: ComponentChildren;
    /** A cell that opens what stands over the dock: whether it is open. */
    expanded?: boolean;
    onClick: () => void;
}

export interface DockMic {
    listening: boolean;
    /** The browser gives no microphone here (a phone over the network): the button says where to speak. */
    unavailable?: boolean;
    /** The microphone is held by another program for now. */
    held?: boolean;
    disabled?: boolean;
    label: string;
    hint?: string;
    onClick: () => void;
}

function Cell({ item }: { item: DockItem }) {
    const { icon: Icon } = item;
    return (
        <button
            type="button"
            class={item.full === undefined ? 'k-dock-cell is-own' : 'k-dock-cell'}
            data-cell={item.id}
            aria-current={item.current ? 'page' : undefined}
            aria-label={item.full && item.full !== item.title ? [item.full, item.badgeLabel].filter(Boolean).join('. ') : undefined}
            aria-haspopup={item.expanded === undefined ? undefined : 'dialog'}
            aria-expanded={item.expanded}
            title={item.full}
            onClick={item.onClick}
        >
            <span class="k-dock-icon">
                {item.picture ?? <Icon size={18} />}
                <Badge count={item.count} dot={item.dot && !item.count} label={item.badgeLabel} />
            </span>
            <span class="k-dock-label" data-name={item.title}>
                {item.title}
            </span>
        </button>
    );
}

/**
 * The dock (docs/plans/simpler-hub.md, decision 1): «Чат · Задачи · Стол» on every screen, and beside it the round
 * «Дом». The microphone left the dock: the chat's line has dictation and the call, the desk its own voice button. The
 * apps the person put here stand after the three (docs/plans/app-places.md).
 */
export function Dock({ items, round, label, children }: { items: DockItem[]; round: DockItem; label: string; children?: ComponentChildren }) {
    const { icon: Round } = round;
    return (
        <div class="k-dock-wrap">
            <div class="k-dock-row">
                <nav class="k-dock" aria-label={label} data-dock="bottom">
                    {items.map((item) => (
                        <Cell key={item.id} item={item} />
                    ))}
                </nav>
                <button
                    type="button"
                    class="k-dock-round"
                    aria-label={round.badgeLabel ? `${round.title}. ${round.badgeLabel}` : round.title}
                    title={round.title}
                    aria-current={round.current ? 'page' : undefined}
                    onClick={round.onClick}
                >
                    <Round size={22} />
                    <Badge count={round.count} dot={round.dot && !round.count} label={round.badgeLabel} />
                </button>
                {/* What a cell opened over the dock: beside its glass, not in it, where a second blur draws nothing. */}
                {children}
            </div>
        </div>
    );
}

/** The desk's voice button (decision 12): in the middle above the dock, the panel's microphone as the dock had it. */
export function VoiceButton({ mic }: { mic: DockMic }) {
    const off = mic.unavailable || mic.held;
    return (
        <div class="k-voice-btn-wrap">
            <button
                type="button"
                class={`k-mic${mic.listening ? ' is-listening' : ''}${off ? ' is-off' : ''}`}
                aria-label={mic.label}
                aria-pressed={mic.listening}
                title={mic.hint}
                disabled={mic.disabled}
                onClick={mic.onClick}
            >
                {off ? <KMicOff size={22} /> : <KMic size={22} />}
            </button>
        </div>
    );
}

/** One line of words in the pill is 44 tall (4 + 36 + 4; 50 on a phone): taller, and the words wrapped. */
const PILL_ONE_LINE = 56;

/** Files dropped on a part of the page: whether some are over it now, and what it listens to. None: it takes no files. */
export function useFileDrop(onFiles?: (files: File[]) => void) {
    const [over, setOver] = useState(false);
    const carries = (event: DragEvent) => !!onFiles && !!event.dataTransfer && [...event.dataTransfer.types].includes('Files');
    return {
        over,
        on: {
            onDragOver: (event: DragEvent) => {
                if (!carries(event)) return;
                event.preventDefault();
                setOver(true);
            },
            onDragLeave: (event: DragEvent) => {
                if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) setOver(false);
            },
            onDrop: (event: DragEvent) => {
                if (!carries(event)) return;
                event.preventDefault();
                setOver(false);
                const dropped = [...(event.dataTransfer?.files ?? [])];
                if (dropped.length > 0) onFiles?.(dropped);
            },
        },
    };
}

/**
 * The conversation line: «Напишите или скажите…» above the dock in the chat and in a project. `pill` (the chat's line,
 * docs/plans/landing-chat-tasks.md, §8) is a capsule while the words fit one line and takes the dock's corners once
 * they wrap.
 */
export function Line({
    children,
    label,
    files,
    chips,
    over: above,
    beside,
    onDropFiles,
    onUse,
    shape,
    ringed,
}: {
    children: ComponentChildren;
    label: string;
    /** Over the line and its files: DiVi of a call that goes on. */
    over?: ComponentChildren;
    /** Beside the line: the buttons of a call that goes on. */
    beside?: ComponentChildren;
    /** Under the line: its note. */
    files?: ComponentChildren;
    /** Over the line: the files added to the message (docs/plans/chat-attach.md, 3.1). */
    chips?: ComponentChildren;
    /** Files dropped on the line's area in a browser; the desktop app's window gives them to the gateway instead. */
    onDropFiles?: (files: File[]) => void;
    /** The person came to this line: a press on it, the focus in it. */
    onUse?: () => void;
    shape?: 'pill';
    /** What is typed goes somewhere else than usual: into the list of marks. */
    ringed?: boolean;
}) {
    const drop = useFileDrop(onDropFiles);
    const [tall, setTall] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
        const node = box.current;
        if (shape !== 'pill' || !node || typeof ResizeObserver === 'undefined') return;
        const watch = new ResizeObserver(() => setTall(node.offsetHeight > PILL_ONE_LINE));
        watch.observe(node);
        return () => watch.disconnect();
    }, [shape]);
    return (
        <div class={`k-line-wrap${drop.over ? ' is-drop' : ''}`} onPointerDownCapture={onUse} onFocusCapture={onUse} {...drop.on}>
            {above && <div class="k-line-over">{above}</div>}
            {chips && <div class="k-line-chips">{chips}</div>}
            <div class="k-line-row">
                <div ref={box} class={`k-line${shape === 'pill' ? ' is-pill' : ''}${tall ? ' is-tall' : ''}${ringed ? ' is-marks' : ''}`} role="group" aria-label={label}>
                    {children}
                </div>
                {beside}
            </div>
            {files && <div class="k-line-files">{files}</div>}
        </div>
    );
}

/** The text field of the line: grows with the text up to a few lines; Enter sends, Shift+Enter breaks the line. */
export function LineInput({
    value,
    onInput,
    onEnter,
    placeholder,
    label,
    disabled,
    inputRef,
    onPasteFiles,
}: {
    value: string;
    onInput: (value: string) => void;
    onEnter: () => void;
    /** Files pasted from the clipboard; pasted text stays text. */
    onPasteFiles?: (files: File[]) => void;
    placeholder: string;
    label: string;
    disabled?: boolean;
    inputRef?: RefObject<HTMLTextAreaElement>;
}) {
    const own = useRef<HTMLTextAreaElement>(null);
    const input = inputRef ?? own;
    // The field grows with the words, whoever puts them there, and shrinks back when they are sent.
    useLayoutEffect(() => {
        const node = input.current;
        if (!node) return;
        node.style.height = 'auto';
        node.style.height = `${Math.min(node.scrollHeight, 200)}px`;
    }, [value]);
    return (
        <textarea
            ref={input}
            rows={1}
            class="k-line-input"
            aria-label={label}
            placeholder={placeholder}
            value={value}
            disabled={disabled}
            onInput={(event) => onInput(event.currentTarget.value)}
            onPaste={(event) => {
                const pasted = [...(event.clipboardData?.files ?? [])];
                if (!onPasteFiles || pasted.length === 0) return;
                event.preventDefault();
                onPasteFiles(pasted);
            }}
            onKeyDown={(event: JSX.TargetedKeyboardEvent<HTMLTextAreaElement>) => {
                if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return;
                event.preventDefault();
                onEnter();
            }}
        />
    );
}

export interface FrameNavEntry {
    id: string;
    title: string;
    icon: ComponentType<{ size?: number }>;
    /** A caption above this entry starts a new group: «Агент», «Дом», «Система». */
    group?: string;
    /** The caption's picture; `groupAccent` draws it in the theme's colour. */
    groupIcon?: ComponentType<{ size?: number }>;
    groupAccent?: boolean;
    /** A second line under the name: what a device is. `mark` is the word of it in the theme's colour. */
    sub?: string;
    mark?: string;
    /** Quieter than the rest: a row that adds one or leads out of the list. */
    quiet?: boolean;
    /** Starts a set of its own with no caption: a framed set on a phone; on a computer a gap when `gap` says so. */
    apart?: 'phone' | 'gap';
    end?: ComponentChildren;
    /** What `end` says, for the entry's name: «новая версия» of a dot. */
    said?: string;
    /** A hint under the pointer: where a row that leads away goes. */
    hint?: string;
    /** Asks to be opened (a new version waits): its picture in the theme's colour (owner 19.12). */
    accent?: boolean;
    /** Drawn instead of the icon: an app's own picture. */
    picture?: ComponentChildren;
}

/** A group's caption: its words, with a picture before them where the group has one. */
function GroupCaption({ group, groupIcon: Icon, groupAccent }: FrameNavEntry) {
    return (
        <span class={`k-nav-group${groupAccent ? ' is-accent' : ''}`}>
            {Icon && <Icon size={14} />}
            {group}
        </span>
    );
}

/** A line with one of its words in the theme's colour: «Этот Мак, хаб». Whatever the case it stands in. */
function marked(line: string, word?: string): ComponentChildren {
    const at = word ? line.toLocaleLowerCase().indexOf(word.toLocaleLowerCase()) : -1;
    if (!word || at < 0) return line;
    return (
        <>
            {line.slice(0, at)}
            <span class="k-nav-mark">{line.slice(at, at + word.length)}</span>
            {line.slice(at + word.length)}
        </>
    );
}

/**
 * The list of the settings on the left of the frame, with its groups (board `Settings`). On a phone each group is a
 * framed set of rows with chevrons (board `PhSettings`).
 */
export function FrameNav({
    entries,
    current,
    onPick,
    label,
    top,
    bottom,
}: {
    entries: FrameNavEntry[];
    current: string;
    onPick: (id: string) => void;
    label: string;
    /** Above the groups: the person and «Найти настройку» (docs/plans/simpler-hub.md, H2 and H3). */
    top?: ComponentChildren;
    /** Below them: «Выйти». */
    bottom?: ComponentChildren;
}) {
    const sets: FrameNavEntry[][] = [];
    for (const entry of entries) {
        if (entry.group || entry.apart || sets.length === 0) sets.push([]);
        sets[sets.length - 1].push(entry);
    }
    return (
        <nav class="k-frame-nav" aria-label={label}>
            {top}
            {sets.map((set) => (
                <div key={set[0].id} class="k-nav-block">
                    {set[0].group && <GroupCaption {...set[0]} />}
                    {!set[0].group && set[0].apart === 'gap' && <span class="k-nav-gap" aria-hidden="true" />}
                    <div class="k-nav-set">
                        {set.map((entry) => {
                            const { icon: Icon } = entry;
                            return (
                                <button
                                    key={entry.id}
                                    type="button"
                                    class={`k-nav-item${entry.accent ? ' is-accent' : ''}${entry.sub ? ' has-sub' : ''}${entry.quiet ? ' is-quiet' : ''}`}
                                    // Its name is its page's title, said whole (the hand check of 11.12: read_page saw
                                    // the settings' list as bare buttons).
                                    aria-label={[entry.title, entry.sub, entry.said].filter(Boolean).join(', ')}
                                    aria-current={entry.id === current ? 'page' : undefined}
                                    title={entry.hint}
                                    onClick={() => onPick(entry.id)}
                                >
                                    {entry.picture ?? <Icon size={18} />}
                                    {entry.sub ? (
                                        <span class="k-nav-words">
                                            <span class="k-nav-title">{entry.title}</span>
                                            <span class="k-nav-sub">{marked(entry.sub, entry.mark)}</span>
                                        </span>
                                    ) : (
                                        <span class="k-nav-title">{entry.title}</span>
                                    )}
                                    {entry.end && <span class="k-nav-end">{entry.end}</span>}
                                    <KChevron size={16} class="k-nav-chev" />
                                </button>
                            );
                        })}
                    </div>
                </div>
            ))}
            {bottom}
        </nav>
    );
}

/**
 * The settings frame: the list on the left, the page on the right. On a phone the caller shows one of them. With the
 * list beside it the page scrolls in its own column and the list stands still (kit.css); `page` names what is shown,
 * and another page starts at its top.
 */
export function Frame({ nav, page, children }: { nav?: ComponentChildren; page?: string; children: ComponentChildren }) {
    const main = useRef<HTMLElement>(null);
    useLayoutEffect(() => {
        main.current?.scrollTo({ top: 0 });
    }, [page]);
    return (
        <div class="k-frame">
            {nav}
            <main ref={main} class="k-frame-page">
                {children}
            </main>
        </div>
    );
}

/** «‹ Назад» with the name of the place it leads back to. */
export function Back({ label, onClick, said }: { label: string; onClick: () => void; said?: string }) {
    return (
        <button type="button" class="k-back" aria-label={said ?? tr.kit.backTo(label)} onClick={onClick}>
            <KBackIcon size={18} />
            <span>{label}</span>
        </button>
    );
}

/** A pane beside the chat: the try-on of a widget. The chat gives way to it. */
export function Aside({ children, label }: { children: ComponentChildren; label: string }) {
    return (
        <aside class="k-aside" aria-label={label}>
            {children}
        </aside>
    );
}

/**
 * A panel that slides in from the right over everything, the rest dimmed (the character's panel; owner 01.12: it does
 * not push the chat aside). On a phone it stands between the face and the dock. A tap on the dimmed part, Esc and the
 * panel's own cross close it; the focus goes in and comes back to where it was opened from.
 */
export function Drawer({ children, label, onClose, side = 'right' }: { children: ComponentChildren; label: string; onClose: () => void; side?: 'left' | 'right' }) {
    const box = useRef<HTMLElement>(null);
    useDialogFocus(box, onClose);
    return (
        <Overlay scrim="is-drawer" onDismiss={onClose}>
            <aside ref={box} class={`k-aside k-drawer${side === 'left' ? ' is-left' : ''}`} role="dialog" aria-modal="true" aria-label={label}>
                {children}
            </aside>
        </Overlay>
    );
}

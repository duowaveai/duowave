// The frame of the one interface (docs/plans/one-interface.md, stages 1 and 2): the character's face on top, the top
// bar, the dock with the microphone, the conversation line, the settings frame and the side panel. Drawn as on the
// boards `Main`, `Settings`, `PcFace` and `PcDesk`.

import type { ComponentChildren, JSX } from 'preact';
import { useLayoutEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { Overlay, useDialogFocus } from '../ui/sheet';
import { KBackIcon, KChevron, KMic, KMicOff, type KIcon } from './icons';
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
 * opens the character's panel.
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
}) {
    const t = tr.kit;
    const said = t.faceLabel(name, waiting, running);
    const busy = waiting > 0 || running > 0;
    return (
        <button type="button" class="k-face" aria-label={said} aria-expanded={open ?? false} onClick={onClick}>
            {icon ?? <Mark size={32} live listening={listening} />}
            <span class="k-face-name">{name}</span>
            {busy ? (
                <span class="k-face-line" aria-hidden="true">
                    {waiting > 0 && (
                        <>
                            <Badge count={waiting} />
                            <span class="k-face-wait">{t.waitingWord(waiting)}</span>
                        </>
                    )}
                    {waiting > 0 && running > 0 && <span class="k-face-sep" />}
                    {running > 0 && <span class="k-face-run">{t.runningWords(running)}</span>}
                </span>
            ) : calm ? (
                <span class="k-face-line is-calm" aria-hidden="true">
                    {calm}
                </span>
            ) : (
                // Nothing to say: the pill's place stays empty, so the mark and the name do not jump when it comes.
                <span class="k-face-line is-empty" aria-hidden="true" />
            )}
        </button>
    );
}

/** Top bar: the place on the left (its name or a switch), the face in the centre, search and account on the right. */
export function TopBar({ start, center, end }: { start?: ComponentChildren; center?: ComponentChildren; end?: ComponentChildren }) {
    return (
        <header class="k-top">
            <div class="k-top-start">{start}</div>
            <div class="k-top-mid">{center}</div>
            <div class="k-top-end">{end}</div>
        </header>
    );
}

/** The name of the place on the left of the top bar. */
export function TopTitle({ children }: { children: ComponentChildren }) {
    return <h1 class="k-top-title">{children}</h1>;
}

export interface DockItem {
    id: string;
    title: string;
    icon: KIcon;
    current?: boolean;
    /** A count (updates of the apps) or a dot (a new version, a voice waits). */
    count?: number;
    dot?: boolean;
    badgeLabel?: string;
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
        <button type="button" class="k-dock-cell" aria-current={item.current ? 'page' : undefined} onClick={item.onClick}>
            <span class="k-dock-icon">
                <Icon size={18} />
                <Badge count={item.count} dot={item.dot && !item.count} label={item.badgeLabel} />
            </span>
            {item.title}
        </button>
    );
}

/**
 * The dock: «Чат · Проекты · [микрофон] · Приложения · Настройки» on every screen (the owner's decision 1). The first
 * two cells stand left of the microphone, the rest right of it.
 */
export function Dock({ items, mic, hint, label }: { items: DockItem[]; mic: DockMic; hint?: string; label: string }) {
    const left = items.slice(0, 2);
    const right = items.slice(2);
    const off = mic.unavailable || mic.held;
    return (
        <div class="k-dock-wrap">
            <nav class="k-dock" aria-label={label} data-dock="bottom">
                {left.map((item) => (
                    <Cell key={item.id} item={item} />
                ))}
                <button
                    type="button"
                    class={`k-mic${mic.listening ? ' is-listening' : ''}${off ? ' is-off' : ''}`}
                    aria-label={mic.label}
                    aria-pressed={mic.listening}
                    // «Держите ⌥ L в любой программе…» is the microphone's tooltip: a line under the dock took its height
                    // from every page (owner 05.12).
                    title={mic.hint ?? hint}
                    disabled={mic.disabled}
                    onClick={mic.onClick}
                >
                    {off ? <KMicOff size={22} /> : <KMic size={22} />}
                </button>
                {right.map((item) => (
                    <Cell key={item.id} item={item} />
                ))}
            </nav>
        </div>
    );
}

/** The conversation line: «Напишите или скажите…» above the dock in the chat and in a project. */
export function Line({
    children,
    label,
    files,
    chips,
    onDropFiles,
}: {
    children: ComponentChildren;
    label: string;
    /** Under the line: its note. */
    files?: ComponentChildren;
    /** Over the line: the files added to the message (docs/plans/chat-attach.md, 3.1). */
    chips?: ComponentChildren;
    /** Files dropped on the line's area in a browser; the desktop app's window gives them to the gateway instead. */
    onDropFiles?: (files: File[]) => void;
}) {
    const [over, setOver] = useState(false);
    const carries = (event: DragEvent) => !!onDropFiles && !!event.dataTransfer && [...event.dataTransfer.types].includes('Files');
    return (
        <div
            class={`k-line-wrap${over ? ' is-drop' : ''}`}
            onDragOver={(event) => {
                if (!carries(event)) return;
                event.preventDefault();
                setOver(true);
            }}
            onDragLeave={(event) => {
                if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) setOver(false);
            }}
            onDrop={(event) => {
                if (!carries(event)) return;
                event.preventDefault();
                setOver(false);
                const dropped = [...(event.dataTransfer?.files ?? [])];
                if (dropped.length > 0) onDropFiles?.(dropped);
            }}
        >
            {chips && <div class="k-line-chips">{chips}</div>}
            <div class="k-line" role="group" aria-label={label}>
                {children}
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
    inputRef?: preact.Ref<HTMLTextAreaElement>;
}) {
    const grow = (node: HTMLTextAreaElement) => {
        node.style.height = 'auto';
        node.style.height = `${Math.min(node.scrollHeight, 200)}px`;
    };
    return (
        <textarea
            ref={inputRef}
            rows={1}
            class="k-line-input"
            aria-label={label}
            placeholder={placeholder}
            value={value}
            disabled={disabled}
            onInput={(event) => {
                const node = event.currentTarget as HTMLTextAreaElement;
                grow(node);
                onInput(node.value);
            }}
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
    icon: KIcon;
    /** A caption above this entry starts a new group: «Агент», «Дом», «Система». */
    group?: string;
    end?: ComponentChildren;
}

/**
 * The list of the settings on the left of the frame, with its groups (board `Settings`). On a phone each group is a
 * framed set of rows with chevrons (board `PhSettings`).
 */
export function FrameNav({ entries, current, onPick, label }: { entries: FrameNavEntry[]; current: string; onPick: (id: string) => void; label: string }) {
    const sets: FrameNavEntry[][] = [];
    for (const entry of entries) {
        if (entry.group || sets.length === 0) sets.push([]);
        sets[sets.length - 1].push(entry);
    }
    return (
        <nav class="k-frame-nav" aria-label={label}>
            {sets.map((set) => (
                <div key={set[0].id} class="k-nav-block">
                    {set[0].group && <span class="k-nav-group">{set[0].group}</span>}
                    <div class="k-nav-set">
                        {set.map((entry) => {
                            const { icon: Icon } = entry;
                            return (
                                <button
                                    key={entry.id}
                                    type="button"
                                    class="k-nav-item"
                                    aria-current={entry.id === current ? 'page' : undefined}
                                    onClick={() => onPick(entry.id)}
                                >
                                    <Icon size={18} />
                                    <span class="k-nav-title">{entry.title}</span>
                                    {entry.end && <span class="k-nav-end">{entry.end}</span>}
                                    <KChevron size={16} class="k-nav-chev" />
                                </button>
                            );
                        })}
                    </div>
                </div>
            ))}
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
export function Drawer({ children, label, onClose }: { children: ComponentChildren; label: string; onClose: () => void }) {
    const box = useRef<HTMLElement>(null);
    useDialogFocus(box, onClose);
    return (
        <Overlay scrim="is-drawer" onDismiss={onClose}>
            <aside ref={box} class="k-aside k-drawer" role="dialog" aria-modal="true" aria-label={label}>
                {children}
            </aside>
        </Overlay>
    );
}

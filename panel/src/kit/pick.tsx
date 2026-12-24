// A choice as a chip: its picture shows what is chosen, and its menu shows every choice with a picture of its own (the
// system's own list shows none). Chips stand side by side in `Picks`; a menu opens under the row, as wide as the row
// lets it. A press on them leaves the keyboard where it was: a field beside them stays in use.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { KCheck } from './icons';
import './areas/pick.css';

export interface PickItem {
    id: string;
    icon?: ComponentChildren;
    title: string;
    /** A line under it. */
    sub?: string;
    disabled?: boolean;
}

/** The choices of one question: one of them is on. */
export interface PickPart {
    title?: string;
    note?: string;
    value: string;
    items: PickItem[];
    onPick: (id: string) => void;
}

/** `tight`: only what is chosen keeps its words. */
export function Picks({ tight, children }: { tight?: boolean; children: ComponentChildren }) {
    return (
        // The field keeps the keyboard while a chip or a choice is pressed.
        <div class={`k-picks${tight ? ' is-tight' : ''}`} onMouseDown={(event) => event.preventDefault()}>
            {children}
        </div>
    );
}

export function Pick({
    label,
    icon,
    words,
    chosen,
    bare,
    parts,
    foot,
}: {
    /** What is chosen here: «Кто сделает». */
    label: string;
    icon: ComponentChildren;
    /** What is chosen now. */
    words: string;
    /** Something else than usual is chosen: its words stand by the picture however narrow the row is. */
    chosen?: boolean;
    /** Its usual choice is nothing at all: then the picture is enough. */
    bare?: boolean;
    parts: PickPart[];
    /** Under the choices: where they are set up. */
    foot?: { icon?: ComponentChildren; title: string; act: () => void };
}) {
    const [open, setOpen] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    const face = useRef<HTMLButtonElement>(null);
    const menu = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (!open) return;
        const away = (event: PointerEvent) => {
            if (!box.current?.contains(event.target as Node)) setOpen(false);
        };
        const key = (event: KeyboardEvent) => {
            if (event.key === 'Escape') {
                event.preventDefault();
                event.stopPropagation();
                setOpen(false);
                if (menu.current?.contains(document.activeElement)) face.current?.focus();
                return;
            }
            const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
            if (!step) return;
            event.preventDefault();
            const items = [...(menu.current?.querySelectorAll<HTMLElement>('button:not(:disabled)') ?? [])];
            const at = items.indexOf(document.activeElement as HTMLElement);
            items[at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length]?.focus();
        };
        window.addEventListener('pointerdown', away, true);
        window.addEventListener('keydown', key, true);
        return () => {
            window.removeEventListener('pointerdown', away, true);
            window.removeEventListener('keydown', key, true);
        };
    }, [open]);
    // Under its chip, and inside the row.
    useLayoutEffect(() => {
        const list = menu.current;
        const row = list?.offsetParent as HTMLElement | null;
        if (!list || !row || !face.current) return;
        list.style.left = `${Math.max(0, Math.min(face.current.offsetLeft, row.clientWidth - list.offsetWidth))}px`;
        list.querySelector('[aria-checked="true"]')?.scrollIntoView({ block: 'nearest' });
    }, [open]);
    const close = () => {
        setOpen(false);
        if (menu.current?.contains(document.activeElement)) face.current?.focus();
    };
    const press = () => {
        // The keyboard on a phone's screen would cover the menu.
        if (!open && window.matchMedia('(pointer: coarse)').matches) (document.activeElement as HTMLElement | null)?.blur();
        setOpen(!open);
    };
    return (
        <div class={`k-pick${chosen ? ' is-chosen' : bare ? ' is-bare' : ''}`} ref={box}>
            <button ref={face} type="button" class="k-pick-face" aria-label={`${label}: ${words}`} title={`${label}: ${words}`} aria-haspopup="menu" aria-expanded={open} onClick={press}>
                {icon}
                <span class="k-pick-words">{words}</span>
            </button>
            {open && (
                <div class="k-menu k-pick-menu" role="menu" aria-label={label} ref={menu}>
                    {parts.map((part, at) => (
                        <div key={part.title ?? at} class="k-pick-part" role="group" aria-label={part.title ?? label}>
                            {part.title && <p class="k-menu-label">{part.title}</p>}
                            {part.note && <p class="k-pick-note">{part.note}</p>}
                            {part.items.map((item) => (
                                <button
                                    key={item.id}
                                    type="button"
                                    role="menuitemradio"
                                    aria-checked={item.id === part.value}
                                    class="k-menu-item"
                                    disabled={item.disabled}
                                    onClick={() => {
                                        close();
                                        part.onPick(item.id);
                                    }}
                                >
                                    <span class="k-pick-icon">{item.icon}</span>
                                    <span class="k-pick-text">
                                        <span class="k-menu-words">{item.title}</span>
                                        {item.sub && <span class="k-pick-sub">{item.sub}</span>}
                                    </span>
                                    {item.id === part.value && <KCheck size={16} />}
                                </button>
                            ))}
                        </div>
                    ))}
                    {foot && (
                        <div class="k-pick-part">
                            <button
                                type="button"
                                role="menuitem"
                                class="k-menu-item"
                                onClick={() => {
                                    close();
                                    foot.act();
                                }}
                            >
                                <span class="k-pick-icon">{foot.icon}</span>
                                <span class="k-menu-words">{foot.title}</span>
                            </button>
                        </div>
                    )}
                </div>
            )}
        </div>
    );
}

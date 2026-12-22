// A model picked from a drop-down list (owner 19.12, sketch design-drafts/model-picker-sketch, variant Б): the row shows
// the model and its account, a press opens the list under it: a search, the accounts as small headings, four models of
// each and «Ещё N», one line per model with a mark only where it says something («дома», «советуем»). With two or three
// keys a list of every model of every account was a page to scroll; here it is shut until wanted. Open, the list is
// a small window of its own over the rows (owner 20.12: «окно поверх, а не внутри»), placed by the button and kept
// there while the page scrolls; it opens upward when there is no room under the button.

import { createPortal } from 'preact/compat';
import { useLayoutEffect, useEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { KCheck, KChevronDown } from '../kit/icons';
import '../ui/model-combo.css';

export interface ComboOption {
    value: string;
    title: string;
    /** A line after the title, for the items without a model («одна модель на всё»). */
    note?: string;
    /** Thinks at home, with no internet. */
    home?: boolean;
    /** Its service advises it for this. */
    advised?: boolean;
}

export interface ComboGroup {
    id: string;
    title: string;
    options: ComboOption[];
}

/** Models of an account shown before «Ещё N». */
const FIRST = 4;
/** The list's width and the room it wants under the button before it opens upward. */
const WIDTH = 360;
const ROOM = 380;
const GAP = 6;

interface Place {
    left: number;
    width: number;
    top?: number;
    bottom?: number;
    maxHeight: number;
}

/** Where the list stands for a button: under it at its right edge, or over it when the screen ends first. */
function placeFor(button: HTMLElement): Place {
    const at = button.getBoundingClientRect();
    const width = Math.min(WIDTH, window.innerWidth - 16);
    const left = Math.max(8, Math.min(at.right - width, window.innerWidth - width - 8));
    const below = window.innerHeight - at.bottom - GAP - 8;
    const above = at.top - GAP - 8;
    if (below >= ROOM || below >= above) return { left, width, top: at.bottom + GAP, maxHeight: below };
    return { left, width, bottom: window.innerHeight - at.top + GAP, maxHeight: above };
}

export function ModelCombo({
    label,
    value,
    blank,
    groups,
    disabled,
    onPick,
}: {
    label: string;
    value: string;
    blank: ComboOption[];
    groups: ComboGroup[];
    disabled?: boolean;
    onPick: (value: string) => void;
}) {
    const t = tr.brain.combo;
    const [open, setOpen] = useState(false);
    const [query, setQuery] = useState('');
    const [more, setMore] = useState<Set<string>>(new Set());
    const box = useRef<HTMLDivElement>(null);
    const button = useRef<HTMLButtonElement>(null);
    const pop = useRef<HTMLDivElement>(null);
    const search = useRef<HTMLInputElement>(null);
    const [place, setPlace] = useState<Place | null>(null);

    // Placed by the button before it is drawn, and again as the window scrolls or the screen changes.
    useLayoutEffect(() => {
        if (!open || !button.current) return;
        const put = () => button.current && setPlace(placeFor(button.current));
        put();
        window.addEventListener('resize', put);
        window.addEventListener('scroll', put, true);
        return () => {
            window.removeEventListener('resize', put);
            window.removeEventListener('scroll', put, true);
        };
    }, [open]);

    // Shut by a press outside the button and the list, or by Escape, which then does not close the window under it.
    useEffect(() => {
        if (!open) return;
        search.current?.focus();
        const away = (event: PointerEvent) => {
            const target = event.target as Node;
            if (!box.current?.contains(target) && !pop.current?.contains(target)) setOpen(false);
        };
        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape') return;
            event.preventDefault();
            event.stopPropagation();
            setOpen(false);
            button.current?.focus();
        };
        window.addEventListener('pointerdown', away, true);
        window.addEventListener('keydown', key, true);
        return () => {
            window.removeEventListener('pointerdown', away, true);
            window.removeEventListener('keydown', key, true);
        };
    }, [open]);

    const found = (() => {
        for (const option of blank) if (option.value === value) return { title: option.title, where: '' };
        for (const group of groups)
            for (const option of group.options) if (option.value === value) return { title: option.title, where: group.title };
        return null;
    })();
    const q = query.trim().toLocaleLowerCase();
    const hits = (option: ComboOption) => !q || option.title.toLocaleLowerCase().includes(q);
    const pick = (next: string) => {
        setOpen(false);
        setQuery('');
        if (next !== value) onPick(next);
    };
    const item = (option: ComboOption) => {
        const on = option.value === value;
        return (
            <button
                key={option.value}
                type="button"
                role="option"
                aria-selected={on}
                class={`mc-item${on ? ' is-on' : ''}`}
                onClick={() => pick(option.value)}
            >
                <span class="mc-tick" aria-hidden="true">
                    {on && <KCheck size={14} />}
                </span>
                <span class="mc-name">{option.title}</span>
                {option.note && <span class="mc-note">{option.note}</span>}
                {option.advised && <span class="mc-tag is-advised">{t.advised}</span>}
                {option.home && <span class="mc-tag is-home">{t.home}</span>}
            </button>
        );
    };
    const shownBlank = blank.filter(hits);
    const shownGroups = groups
        .map((group) => {
            const all = group.options.filter(hits);
            // The chosen model always stands in its account's first lines.
            const cut = !q && !more.has(group.id) && all.length > FIRST + 1;
            const first = cut ? [...all.slice(0, FIRST), ...all.slice(FIRST).filter((option) => option.value === value)] : all;
            return { group, first, rest: cut ? all.length - first.length : 0 };
        })
        .filter(({ first }) => first.length > 0);

    return (
        <div class={`mc${open ? ' is-open' : ''}`} ref={box}>
            <button
                ref={button}
                type="button"
                class="mc-button"
                aria-haspopup="listbox"
                aria-expanded={open}
                aria-label={label}
                disabled={disabled}
                onClick={() => setOpen(!open)}
            >
                <span class="mc-value">{found?.title ?? t.none}</span>
                {found?.where && <span class="mc-where">{found.where}</span>}
                <KChevronDown size={16} />
            </button>
            {open &&
                place &&
                createPortal(
                    <div
                        class="mc-pop"
                        ref={pop}
                        style={{
                            left: `${place.left}px`,
                            width: `${place.width}px`,
                            top: place.top === undefined ? undefined : `${place.top}px`,
                            bottom: place.bottom === undefined ? undefined : `${place.bottom}px`,
                            maxHeight: `${place.maxHeight}px`,
                        }}
                    >
                        <input
                            ref={search}
                            class="mc-search"
                            type="search"
                            placeholder={t.search}
                            aria-label={t.search}
                            value={query}
                            onInput={(event) => setQuery((event.target as HTMLInputElement).value)}
                        />
                        <div class="mc-list" role="listbox" aria-label={label}>
                            {shownBlank.map(item)}
                            {shownGroups.map(({ group, first, rest }) => (
                                <div key={group.id} role="group" aria-label={group.title}>
                                    <div class="mc-head">{group.title}</div>
                                    {first.map(item)}
                                    {rest > 0 && (
                                        <button type="button" class="mc-more" onClick={() => setMore((all) => new Set(all).add(group.id))}>
                                            {t.more(rest)}
                                        </button>
                                    )}
                                </div>
                            ))}
                            {shownBlank.length === 0 && shownGroups.length === 0 && <p class="mc-empty">{t.nothing}</p>}
                        </div>
                    </div>,
                    document.body,
                )}
        </div>
    );
}

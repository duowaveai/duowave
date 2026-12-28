// Every setting by its own name (docs/plans/settings-simple.md, the search): «Найти настройку» finds rows, those inside
// «Дополнительно» too, and opens the page at the row. A row is found on its page by the words it shows, so the title
// here is the same key of the dictionary as on the page, and a row needs no id of its own.

import { useEffect } from 'preact/hooks';

import { can } from '../../api';
import { tr } from '../../i18n';
import { usePanel, type PanelState } from '../../shell/context';
import { ROWS, type SetRow } from './row-list';
import { SET_PAGES, type SetPageDef } from './pages';

export type { SetRow };

/** The parameter of the address that names a row: `#/settings/talk?row=marks`. */
export const ROW = 'row';

/** Case and «ё» aside, every word asked for is among these. */
export function said(words: string, asked: string): boolean {
    const plain = (text: string) => text.toLocaleLowerCase().replace(/ё/g, 'е');
    return plain(asked)
        .split(/\s+/)
        .filter(Boolean)
        .every((part) => plain(words).includes(part));
}

const pageOf = (row: SetRow): SetPageDef | undefined => SET_PAGES.find((page) => page.id === row.page);

/** The rows this person has here: the page is theirs, and the row's own condition holds. */
export const rowsShown = (panel: PanelState): SetRow[] =>
    ROWS.filter(
        (row) =>
            pageOf(row)?.shown() &&
            (!row.right || can(row.right)) &&
            (!row.on || row.on === (panel.health?.placement?.role === 'station' ? 'speaker' : 'computer')) &&
            (row.here?.(panel) ?? true),
    );

export const rowById = (id: string | undefined): SetRow | undefined => (id ? ROWS.find((row) => row.id === id) : undefined);

/** Where a found row flashes: its own row, else the part it heads. */
const HEADS = '.k-row-t, .k-row-danger, .k-section-title, .k-h2, .k-h3, .k-win-section-title, .theme-bg-label';
const WAIT_MS = 6000;

const RING_MS = 2700;

/** Puts out the ring of the row asked for before: two rows in a row must not pull the page between them. */
let putOut: (() => void) | null = null;

/** Brings the row to the middle and rings it. A row drawn anew while its data comes (the agent's rights) is ringed again. */
function ring(first: HTMLElement, found: () => HTMLElement | null) {
    const still = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    putOut?.();
    let node = first;
    const mark = () => {
        node.scrollIntoView({ block: 'center', behavior: still ? 'auto' : 'smooth' });
        node.classList.add('k-found');
    };
    const watch = new MutationObserver(() => {
        if (node.isConnected) return;
        const next = found();
        if (!next) return;
        node = next;
        mark();
    });
    watch.observe(document.body, { childList: true, subtree: true });
    const stop = () => {
        window.clearTimeout(timer);
        watch.disconnect();
        node.classList.remove('k-found');
        if (putOut === stop) putOut = null;
    };
    const timer = window.setTimeout(stop, RING_MS);
    putOut = stop;
    mark();
}

/**
 * The page is open at a row the address names: the row is brought to the middle and ringed for a moment. Rows come with
 * their data, so it is looked for until it is there. The parameter leaves the address then: «назад» does not flash it again.
 */
export function useAskedRow(): SetRow | undefined {
    const panel = usePanel();
    const row = panel.link.section === 'settings' ? rowById(panel.link.query[ROW]) : undefined;
    const at = row ? `${row.page}/${row.item ?? ''}/${row.id}` : '';
    useEffect(() => {
        if (!row) return;
        putOut?.();
        const titles = [row.title(), ...(row.also?.() ?? [])].map((title) => title.trim());
        const box = () => document.querySelector('.k-frame-page') ?? document.body;
        const found = (): HTMLElement | null => {
            const heads = [...box().querySelectorAll<HTMLElement>(HEADS)];
            // Its own title first: `also` is where to look while the row itself is not there.
            const head = titles.map((title) => heads.find((node) => node.textContent?.trim() === title)).find(Boolean);
            return head ? (head.closest<HTMLElement>('.k-row') ?? head.closest<HTMLElement>('section') ?? head) : null;
        };
        let done = false;
        const finish = (node: HTMLElement | null) => {
            if (done) return;
            done = true;
            watch.disconnect();
            window.clearTimeout(timer);
            if (node) {
                ring(node, found);
            }
            const { [ROW]: _row, ...query } = panel.link.query;
            panel.openItem('settings', row.page, panel.link.item ?? null, query, true);
        };
        const look = () => {
            const node = found();
            if (node) finish(node);
        };
        const watch = new MutationObserver(look);
        watch.observe(box(), { childList: true, subtree: true, characterData: true });
        const timer = window.setTimeout(() => finish(null), WAIT_MS);
        const first = window.setTimeout(look, 60);
        return () => {
            watch.disconnect();
            window.clearTimeout(timer);
            window.clearTimeout(first);
        };
    }, [at]);
    return row;
}

/** Where a found row stands, in words: «Разговор, Дополнительно»; «Возможности, Диктовка». */
export function rowPlace(row: SetRow, title: (id: SetPageDef['id']) => string): string {
    const page = pageOf(row);
    return [page?.parent && title(page.parent), title(row.page), row.deep && tr.kit.fold].filter(Boolean).join(', ');
}

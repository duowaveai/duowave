// Words of a text: selected by hand, or a paragraph by a press. They are found again by what stands before them, also
// when the text around has changed or was marked on a phone.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { isWords, type WordsPlace } from '../model';
import { GHOST, allOf, isMarked, isNow, type Layer } from './layer';

/** The paragraphs of a text, whatever drew it: one after another as the hub counts them. */
const PARAGRAPH = 'h1, h2, h3, h4, h5, h6, p, li, pre, table';
/** So many characters before the words tell them from the same ones elsewhere. */
const BEFORE = 40;
/** A selection on a phone settles this long after its handles stop. */
const SETTLED_MS = 450;

interface Letters {
    /** The letters with no spaces: another line's end does not hide the words. */
    text: string;
    at: Array<[Text, number]>;
}

const paragraphsOf = (box: Element): Element[] => [...box.querySelectorAll(PARAGRAPH)].filter((one) => !one.parentElement?.closest(PARAGRAPH) || !box.contains(one.parentElement.closest(PARAGRAPH)));

function lettersOf(box: Node): Letters {
    const walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
    const found: Letters = { text: '', at: [] };
    const parts: string[] = [];
    for (let node = walk.nextNode() as Text | null; node; node = walk.nextNode() as Text | null)
        for (let at = 0; at < node.data.length; at += 1)
            if (!/\s/.test(node.data[at])) {
                parts.push(node.data[at]);
                found.at.push([node, at]);
            }
    found.text = parts.join('');
    return found;
}

const bare = (text: string): string => text.replace(/\s+/g, '');

/** The words of a place in what is drawn; the nearest to its paragraph when they stand in several places. */
function rangeOf(box: Element, letters: Letters, place: WordsPlace): Range | null {
    const quote = bare(place.quote);
    if (!quote) return null;
    const before = bare(place.before ?? '');
    const paragraph = place.block === undefined ? undefined : paragraphsOf(box)[place.block];
    const near = paragraph ? letters.at.findIndex(([node]) => paragraph.contains(node)) : 0;
    const all = (words: string, lead: number): number[] => {
        const found: number[] = [];
        for (let at = letters.text.indexOf(words); at >= 0; at = letters.text.indexOf(words, at + 1)) found.push(at + lead);
        return found;
    };
    const where = before ? all(before + quote, before.length) : [];
    const from = (where.length > 0 ? where : all(quote, 0)).sort((one, two) => Math.abs(one - near) - Math.abs(two - near))[0];
    if (from === undefined) return null;
    const [first, last] = [letters.at[from], letters.at[from + quote.length - 1]];
    const range = document.createRange();
    range.setStart(first[0], first[1]);
    range.setEnd(last[0], last[1] + 1);
    return range;
}

/** What a range says: a new paragraph from a new line. */
function saidIn(box: Element, range: Range): string {
    const paragraphs = paragraphsOf(box);
    const walk = document.createTreeWalker(box, NodeFilter.SHOW_TEXT);
    let said = '';
    let last = -1;
    for (let node = walk.nextNode() as Text | null; node; node = walk.nextNode() as Text | null) {
        if (!range.intersectsNode(node)) continue;
        const piece = node.data.slice(node === range.startContainer ? range.startOffset : 0, node === range.endContainer ? range.endOffset : undefined);
        const paragraph = paragraphs.findIndex((one) => one.contains(node));
        said += (said && paragraph !== last ? '\n' : '') + piece;
        last = paragraph;
    }
    return said.trim();
}

function placeOf(box: Element, range: Range): WordsPlace | null {
    const quote = saidIn(box, range);
    if (!quote) return null;
    const paragraphs = paragraphsOf(box);
    // A plain text is one paragraph however long it is: its number says nothing.
    const block = paragraphs.length > 1 ? paragraphs.findIndex((one) => one.contains(range.startContainer) || range.intersectsNode(one)) : -1;
    const lead = document.createRange();
    lead.setStart(block >= 0 ? paragraphs[block] : box, 0);
    lead.setEnd(range.startContainer, range.startOffset);
    const before = lead.toString().slice(-BEFORE).trimStart();
    return { quote, ...(before.trim() ? { before } : {}), ...(block >= 0 ? { block } : {}) };
}

interface Drawn {
    key: string;
    n: number;
    words: string;
    rects: Array<{ left: number; top: number; width: number; height: number }>;
}

/** A paper with its words marked. With no marks it is the paper alone. */
export function MarkedText({ layer, children }: { layer?: Layer; children: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    const paper = useRef<HTMLDivElement>(null);
    const [drawn, setDrawn] = useState<Drawn[]>([]);
    const [wide, setWide] = useState(0);
    const marked = isMarked(layer);
    const shown = marked ? allOf(layer).filter((mark) => isWords(mark.place)) : [];
    const key = shown.map((mark) => `${mark.key}:${mark.n}:${JSON.stringify(mark.place)}`).join('|');
    useEffect(() => {
        if (!paper.current || !marked) return;
        const watch = new ResizeObserver(() => setWide((count) => count + 1));
        watch.observe(paper.current);
        return () => watch.disconnect();
    }, [marked]);
    useLayoutEffect(() => {
        if (!paper.current || !box.current || shown.length === 0) return setDrawn([]);
        const seen = box.current.getBoundingClientRect();
        const letters = lettersOf(paper.current);
        setDrawn(
            shown.flatMap((mark) => {
                const range = rangeOf(paper.current!, letters, mark.place as WordsPlace);
                if (!range) return [];
                const rects = [...range.getClientRects()].filter((rect) => rect.width > 1 && rect.height > 1);
                return [{ key: mark.key, n: mark.n, words: mark.words, rects: rects.map((rect) => ({ left: rect.left - seen.left, top: rect.top - seen.top, width: rect.width, height: rect.height })) }];
            }),
        );
    }, [key, wide]);
    const looked = marked ? drawn.find((mark) => isNow(layer, mark.key) && mark.key !== GHOST) : undefined;
    useEffect(() => {
        if (looked) box.current?.querySelector('[data-now]')?.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }, [looked?.key, layer?.looked]);
    useChosen(paper, layer);
    return (
        <div ref={box} class={`k-mk-text${layer?.on ? ' is-on' : ''}`}>
            <div ref={paper}>{children}</div>
            {marked &&
                drawn.map((mark) => {
                    const now = isNow(layer, mark.key);
                    const first = mark.rects[0];
                    return (
                        <>
                            {mark.rects.map((rect, at) => (
                                <i key={`${mark.key}/${at}`} class={`k-mk-words${now ? ' is-now' : ''}`} style={px(rect)} />
                            ))}
                            {first && mark.n > 0 && (
                                <button key={mark.key} type="button" class={`k-mk-at${now ? ' is-now' : ''}`} data-now={now || undefined} style={{ top: `${first.top - 11}px`, left: `${Math.max(4, first.left - 15)}px` }} aria-label={tr.marks.mark(mark.n, mark.words)} title={mark.words || undefined} onClick={() => layer.press(mark.key)}>
                                    {mark.n}
                                </button>
                            )}
                        </>
                    );
                })}
        </div>
    );
}

const px = (rect: Drawn['rects'][0]) => ({ left: `${rect.left}px`, top: `${rect.top}px`, width: `${rect.width}px`, height: `${rect.height}px` });

/** Words selected in the paper, or a pressed paragraph, become the place. */
function useChosen(paper: { current: HTMLDivElement | null }, layer?: Layer): void {
    const on = !!layer?.on;
    const pick = useRef(layer?.pick);
    pick.current = layer?.pick;
    useEffect(() => {
        const node = paper.current;
        if (!on || !node) return;
        let held = false;
        let timer = 0;
        const selected = (): Range | null => {
            const selection = window.getSelection();
            if (!selection || selection.isCollapsed || selection.rangeCount === 0) return null;
            const range = selection.getRangeAt(0);
            return node.contains(range.startContainer) && node.contains(range.endContainer) ? range : null;
        };
        const take = (range: Range | null) => {
            const place = range && placeOf(node, range);
            if (place) pick.current?.(place);
            return !!place;
        };
        const down = () => (held = true);
        const cancel = () => (held = false);
        const up = (event: PointerEvent) => {
            held = false;
            // The selection of this press stands a moment after it.
            window.setTimeout(() => {
                if (take(selected())) return;
                const paragraph = (event.target as Element | null)?.closest?.(PARAGRAPH);
                if (!paragraph || !node.contains(paragraph) || !paragraph.textContent?.trim()) return;
                const range = document.createRange();
                range.selectNodeContents(paragraph);
                take(range);
            });
        };
        const changed = () => {
            window.clearTimeout(timer);
            timer = window.setTimeout(() => !held && take(selected()), SETTLED_MS);
        };
        node.addEventListener('pointerdown', down);
        node.addEventListener('pointerup', up);
        node.addEventListener('pointercancel', cancel);
        document.addEventListener('selectionchange', changed);
        return () => {
            window.clearTimeout(timer);
            node.removeEventListener('pointerdown', down);
            node.removeEventListener('pointerup', up);
            node.removeEventListener('pointercancel', cancel);
            document.removeEventListener('selectionchange', changed);
        };
    }, [on]);
}

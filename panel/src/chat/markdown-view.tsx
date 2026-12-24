// An answer's words with their Markdown drawn (chat/markdown.ts reads it). Every word goes in as text, never as HTML;
// a link opens in a new tab, which the DuoWave app hands to the system browser (desktop main.rs, on_new_window).
// An answer that comes while the chat is open is typed out (chat/reveal.ts): the part shown is read as a streaming
// answer (`live`), so a mark cut by the reveal never flickers, and a caret stands at its end while it types.

import { createContext } from 'preact';
import { useContext, useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { KCheck, KCopy } from '../kit/icons';

import { isAmount, parseMarkdown, type Block, type Inline } from './markdown';
import { noteShown, reducedMotion, revealFrom, revealed, shownOf, startOf, step, type Reveal } from './reveal';

/** The lines that came while this chat is open: they are typed, the ones it opened with are not. */
export const FreshLines = createContext<(id: number) => boolean>(() => false);

/** Whether a line came while the chat is open. */
export const useFresh = (id: number): boolean => useContext(FreshLines)(id);

/**
 * How the words come in. `stream`: an answer the hub is still writing, typed from its buffer, its progress handed to
 * the line written after it; `new`: a line that came while the chat is open, typed from where the stream left it.
 */
export type RevealMode = 'stream' | 'new';

/** The words of an answer; `live` while the hub still writes them, `reveal` to type them out. */
export function Words({ text, live, reveal }: { text: string; live?: boolean; reveal?: RevealMode }) {
    const { shown, typing } = useRevealed(text, reveal);
    const partly = typing || !!live;
    const blocks = useMemo(() => parseMarkdown(shown, partly), [shown, partly]);
    return <div class={`k-chat-words k-md${partly ? ' is-typing' : ''}`}>{blocks.map(block)}</div>;
}

/** The part of `text` shown now; without a reveal (or with less motion asked) all of it. */
function useRevealed(text: string, mode?: RevealMode): { shown: string; typing: boolean } {
    const animate = useMemo(() => !!mode && !reducedMotion(), [mode]);
    const state = useRef<Reveal | null>(null);
    if (animate && !state.current) {
        const now = performance.now();
        // The first word stands at once: a bubble is never empty while the rest types.
        const first = /^\s*\S+\s*/.exec(text)?.[0].length ?? 0;
        state.current = revealFrom(Math.max(first, mode === 'new' ? startOf(text, now) : 0), now);
    }
    const [shown, setShown] = useState(() => state.current?.shown ?? text.length);
    const latest = useRef(text);
    latest.current = text;
    useEffect(() => {
        if (!animate || !state.current) return;
        let frame = 0;
        const run = (now: number) => {
            const words = latest.current;
            const next = step(state.current!, words, now);
            state.current = next;
            const drawn = shownOf(next, words);
            if (mode === 'stream') noteShown(words, drawn, now);
            setShown(drawn);
            frame = revealed(next, words) ? 0 : requestAnimationFrame(run);
        };
        frame = requestAnimationFrame(run);
        return () => cancelAnimationFrame(frame);
    }, [animate, text]);
    if (!animate) return { shown: text, typing: false };
    const count = Math.min(shown, text.length);
    return { shown: text.slice(0, count), typing: count < text.length };
}

function block(node: Block, at: number) {
    switch (node.t) {
        case 'p':
            return <p key={at}>{node.inline.map(inline)}</p>;
        case 'h':
            return (
                <p key={at} class={`k-md-h is-h${Math.min(node.level, 4)}`} role="heading" aria-level={node.level}>
                    {node.inline.map(inline)}
                </p>
            );
        case 'list': {
            const items = node.items.map((item, n) => <li key={n}>{item.map(block)}</li>);
            return node.ordered ? (
                <ol key={at} start={node.start === 1 ? undefined : node.start}>
                    {items}
                </ol>
            ) : (
                <ul key={at}>{items}</ul>
            );
        }
        case 'quote':
            return <blockquote key={at}>{node.blocks.map(block)}</blockquote>;
        case 'code':
            return <CodeBlock key={at} text={node.text} lang={node.lang} />;
        case 'table':
            // A wide one is scrolled inside itself: the talk keeps its width.
            return (
                <div key={at} class="k-md-table" tabIndex={0}>
                    <table>
                        <thead>
                            <tr>
                                {node.head.map((cell, n) => (
                                    <th key={n} scope="col" class={`is-${node.sides[n]}`}>
                                        {cell.map(inline)}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody>
                            {node.rows.map((row, n) => (
                                <tr key={n}>
                                    {row.map((cell, column) => (
                                        <td key={column} class={`is-${node.sides[column]}${isAmount(cell) ? ' is-amount' : ''}`}>
                                            {cell.map(inline)}
                                        </td>
                                    ))}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            );
        case 'hr':
            return <hr key={at} />;
    }
}

/** A block of code (or any text in ``` fences): as written, in a frame, with «Копировать» at its corner. */
function CodeBlock({ text, lang }: { text: string; lang: string }) {
    const t = tr.chat;
    const [copied, setCopied] = useState(false);
    const box = useRef<HTMLPreElement>(null);
    useEffect(() => setCopied(false), [text]);
    const copy = async () => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1_600);
        } catch {
            // The clipboard needs HTTPS (a phone on the home's address): the text is selected, the person copies it.
            const code = box.current?.querySelector('code');
            const selection = window.getSelection();
            if (!code || !selection) return;
            const range = document.createRange();
            range.selectNodeContents(code);
            selection.removeAllRanges();
            selection.addRange(range);
        }
    };
    const Icon = copied ? KCheck : KCopy;
    return (
        <div class="k-md-code">
            <pre ref={box} data-lang={lang || undefined}>
                <code>{text}</code>
            </pre>
            <button type="button" class="k-md-copy" onClick={copy} aria-label={copied ? t.codeCopied : t.copyCode} title={copied ? t.codeCopied : t.copyCode}>
                <Icon size={15} />
            </button>
        </div>
    );
}

function inline(node: Inline, at: number) {
    switch (node.t) {
        case 'text':
            return node.text;
        case 'br':
            return <br key={at} />;
        case 'code':
            // A tag of raw HTML and a file's path wear the look of code, as text.
            return (
                <code key={at} class={node.of ? `is-${node.of}` : undefined}>
                    {node.text}
                </code>
            );
        case 'strong':
            return <strong key={at}>{node.children.map(inline)}</strong>;
        case 'em':
            return <em key={at}>{node.children.map(inline)}</em>;
        case 'del':
            return <del key={at}>{node.children.map(inline)}</del>;
        case 'span':
            return <span key={at}>{node.children.map(inline)}</span>;
        case 'link':
            return (
                <a key={at} class="k-link" href={node.href} target="_blank" rel="noopener noreferrer">
                    {node.children.map(inline)}
                </a>
            );
    }
}

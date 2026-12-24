// A file read for the screen (docs/plans/task-threads.md, section 6): plain text, Markdown, a document with its
// headings, lists and tables, a table with a tab for each of its sheets. The gateway reads the file and sends its
// words (`…/results/{id}/text`); a small view asks for the beginning alone.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type ReadBlock, type ReadRun, type ReadView } from '../api';
import { Words } from '../chat/markdown-view';
import { tr } from '../i18n';

const read = new Map<string, ReadView>();
const MOST = 60;

/** A version's words; `head`: its beginning. */
export function useRead(id: string, version: number, head: boolean): { view: ReadView | null; problem: string | null } {
    const key = `${id}/${version}/${head ? 'head' : 'whole'}`;
    const [view, setView] = useState<ReadView | null>(read.get(key) ?? null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        const known = read.get(key);
        setView(known ?? null);
        setProblem(null);
        if (known) return;
        const stop = new AbortController();
        api.resultText(id, version, head, stop.signal)
            .then((found) => {
                read.set(key, found);
                if (read.size > MOST) read.delete(read.keys().next().value!);
                if (!stop.signal.aborted) setView(found);
            })
            .catch((error) => !stop.signal.aborted && setProblem(problemOf(error)));
        return () => stop.abort();
    }, [key]);
    return { view, problem };
}

/** The words as a sheet of paper; `small`: nothing in it is pressed. */
export function ReadBody({ view, small }: { view: ReadView; small?: boolean }) {
    return (
        <>
            {view.kind === 'table' ? (
                <Sheets view={view} small={small} />
            ) : (
                <div class={`k-rs-paper is-${view.kind}`}>
                    {view.kind === 'document' ? <Blocks blocks={view.blocks} /> : view.kind === 'markdown' ? <Words text={view.text} /> : <pre>{view.text}</pre>}
                </div>
            )}
            {view.cut && !small && <p class="k-rs-cut">{tr.results.cut}</p>}
        </>
    );
}

const Runs = ({ runs }: { runs: ReadRun[] }) => (
    <>
        {runs.map((run, at) => {
            const text = run.italic ? <i>{run.text}</i> : run.text;
            return run.bold ? <b key={at}>{text}</b> : <span key={at}>{text}</span>;
        })}
    </>
);

type Item = Extract<ReadBlock, { is: 'item' }>;

/** Blocks one after another; items of a list that stand together are one list. */
function Blocks({ blocks }: { blocks: ReadBlock[] }) {
    const groups: Array<ReadBlock | { is: 'list'; items: Item[] }> = [];
    for (const block of blocks) {
        const last = groups[groups.length - 1];
        if (block.is !== 'item') groups.push(block);
        else if (last?.is === 'list') last.items.push(block);
        else groups.push({ is: 'list', items: [block] });
    }
    return (
        <>
            {groups.map((block, at) => {
                switch (block.is) {
                    case 'heading': {
                        const Head = `h${Math.min(Math.max(block.level, 1), 4)}` as 'h1';
                        return (
                            <Head key={at}>
                                <Runs runs={block.runs} />
                            </Head>
                        );
                    }
                    case 'paragraph':
                        return (
                            <p key={at}>
                                <Runs runs={block.runs} />
                            </p>
                        );
                    case 'table':
                        return <Grid key={at} rows={block.rows} />;
                    case 'list':
                        return (
                            <ul key={at}>
                                {block.items.map((item, n) => (
                                    <li key={n} style={{ '--level': item.level }}>
                                        <span class="k-rs-bullet" aria-hidden="true">
                                            {item.number === undefined ? '•' : `${item.number}.`}
                                        </span>
                                        <span>
                                            <Runs runs={item.runs} />
                                        </span>
                                    </li>
                                ))}
                            </ul>
                        );
                    default:
                        return null;
                }
            })}
        </>
    );
}

/** A number in a cell stands at its right, as a table shows it. */
const isNumber = (cell: string): boolean => /^[−-]?[\d\s  .,]*\d\s*[%₽€$£¥฿]?$/.test(cell.trim()) && /\d/.test(cell);

/** A cell longer than this wraps its words; a shorter one stands in one line, and a table wider than its place scrolls. */
const SHORT = 26;

const lookOf = (cell: string): string | undefined => (isNumber(cell) ? 'is-num' : cell.length > SHORT ? 'is-long' : undefined);

/** Whether a column's cells are all numbers: then its head stands over them, at the right. */
const numbersAt = (rows: string[][], at: number): boolean => {
    const cells = rows.map((row) => row[at] ?? '').filter((cell) => cell.trim());
    return cells.length > 0 && cells.every(isNumber);
};

/** Rows of cells, the first one the head. */
function Grid({ rows }: { rows: string[][] }) {
    const wide = Math.max(0, ...rows.map((row) => row.length));
    if (wide === 0) return null;
    const [head, ...body] = rows;
    const cells = (row: string[]) => Array.from({ length: wide }, (_, at) => row[at] ?? '');
    return (
        <div class="k-rs-grid-scroll">
            <table class="k-rs-table">
                <thead>
                    <tr>
                        {cells(head).map((cell, at) => (
                            <th key={at} scope="col" class={numbersAt(body, at) ? 'is-num' : cell.length > SHORT ? 'is-long' : undefined}>
                                {cell}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {body.map((row, n) => (
                        <tr key={n}>
                            {cells(row).map((cell, at) => (
                                <td key={at} class={lookOf(cell)}>
                                    {cell}
                                </td>
                            ))}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}

/** A table: a tab for each sheet, when it has more than one. */
function Sheets({ view, small }: { view: Extract<ReadView, { kind: 'table' }>; small?: boolean }) {
    const [open, setOpen] = useState(0);
    const sheet = view.sheets[Math.min(open, view.sheets.length - 1)];
    if (!sheet || sheet.rows.length === 0) return <p class="k-rs-cut">{tr.results.emptyTable}</p>;
    return (
        <div class="k-rs-paper is-table">
            {!small && view.sheets.length > 1 && (
                <div class="k-rs-sheets" role="tablist" aria-label={tr.results.sheets}>
                    {view.sheets.map((one, at) => (
                        <button key={at} type="button" role="tab" class="k-tk-tab" aria-selected={at === open} onClick={() => setOpen(at)}>
                            {one.name}
                        </button>
                    ))}
                </div>
            )}
            <Grid rows={sheet.rows} />
        </div>
    );
}

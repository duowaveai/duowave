// A file read for the screen (docs/plans/task-threads.md, section 6): plain text, Markdown, a document with its
// headings, lists and tables, a table with a tab for each of its sheets. The gateway reads the file and sends its
// words (`…/results/{id}/text`); a small view asks for the beginning alone.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type ReadBlock, type ReadRun, type ReadSheet, type ReadView } from '../api';
import { Words } from '../chat/markdown-view';
import { tr } from '../i18n';
import { allOf, isMarked, type Layer } from '../marks/kinds/layer';
import { MarkedCells } from '../marks/kinds/table';
import { MarkedText } from '../marks/kinds/text';
import { cellName, isCells } from '../marks/model';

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

/** The words as a sheet of paper; `small`: nothing in it is pressed; `layer`: with marks on them. */
export function ReadBody({ view, small, layer }: { view: ReadView; small?: boolean; layer?: Layer }) {
    return (
        <>
            {view.kind === 'table' ? (
                <Sheets view={view} small={small} layer={layer} />
            ) : (
                <div class={`k-rs-paper is-${view.kind}`}>
                    {small ? (
                        <Read view={view} />
                    ) : (
                        <MarkedText layer={layer}>
                            <Read view={view} />
                        </MarkedText>
                    )}
                </div>
            )}
            {view.cut && !small && <p class="k-rs-cut">{tr.results.cut}</p>}
        </>
    );
}

const Read = ({ view }: { view: Exclude<ReadView, { kind: 'table' }> }) =>
    view.kind === 'document' ? <Blocks blocks={view.blocks} /> : view.kind === 'markdown' ? <Words text={view.text} /> : <pre>{view.text}</pre>;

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

/** Rows of cells, the first one the head. `named`: with the letters of the columns and these numbers of the rows. */
function Grid({ rows, named }: { rows: string[][]; named?: (row: number) => number }) {
    const wide = Math.max(0, ...rows.map((row) => row.length));
    if (wide === 0) return null;
    const [head, ...body] = rows;
    const cells = (row: string[]) => Array.from({ length: wide }, (_, at) => row[at] ?? '');
    const side = (row: number) => named && (
        <th scope="row" class="is-at">
            {named(row)}
        </th>
    );
    const cellOf = (row: number, at: number) => named && cellName(at, named(row));
    return (
        <div class="k-rs-grid-scroll">
            <table class="k-rs-table">
                <thead>
                    {named && (
                        <tr class="is-letters">
                            <td class="is-at" />
                            {cells(head).map((_, at) => (
                                <th key={at} scope="col" class="is-at">
                                    {cellName(at, 0).slice(0, -1)}
                                </th>
                            ))}
                        </tr>
                    )}
                    <tr>
                        {side(0)}
                        {cells(head).map((cell, at) => (
                            <th key={at} scope="col" data-cell={cellOf(0, at)} class={numbersAt(body, at) ? 'is-num' : cell.length > SHORT ? 'is-long' : undefined}>
                                {cell}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {body.map((row, n) => (
                        <tr key={n}>
                            {side(n + 1)}
                            {cells(row).map((cell, at) => (
                                <td key={at} data-cell={cellOf(n + 1, at)} class={lookOf(cell)}>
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

/** The number a row has in its sheet. */
const numbersOf = (sheet: ReadSheet) => (row: number) => sheet.numbers?.[row] ?? row + 1;

/** A table: a tab for each sheet, when it has more than one. */
function Sheets({ view, small, layer }: { view: Extract<ReadView, { kind: 'table' }>; small?: boolean; layer?: Layer }) {
    const [open, setOpen] = useState(0);
    // The mark looked at may stand on another sheet.
    const looked = layer && allOf(layer).find((mark) => mark.key === layer.now)?.place;
    const its = isCells(looked) ? looked.sheet : undefined;
    useEffect(() => {
        const at = view.sheets.findIndex((one) => one.name === its);
        if (at >= 0) setOpen(at);
    }, [its, layer?.looked]);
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
            {isMarked(layer) ? (
                <MarkedCells key={sheet.name} layer={layer} sheet={view.sheets.length > 1 ? sheet.name : undefined}>
                    <Grid rows={sheet.rows} named={numbersOf(sheet)} />
                </MarkedCells>
            ) : (
                <Grid rows={sheet.rows} />
            )}
        </div>
    );
}

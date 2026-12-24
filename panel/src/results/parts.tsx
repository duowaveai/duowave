// A result where it stands among other things (docs/plans/task-threads.md, sections 9 and 10): a chip in an answer, a
// card on a task's shelf and in the gallery, the mark of what a person's words are about. Each shows the thing itself
// drawn small, and a press opens it.

import type { AboutView, ResultView } from '../api';
import type { OpenResult } from '../chat/open';
import { tr } from '../i18n';
import { KSpot } from '../kit/icons';
import { kindIcon, kindWords } from './kinds';
import { Small } from './small';

/** The version a press opens: the one drawn here, or none when that is the newest (its address stays the thing's own). */
const versionOf = (result: ResultView): number | undefined => (result.version < result.newest ? result.version : undefined);

/** «Таблица, XLSX · версия 3». */
export function resultWords(result: ResultView): string {
    const words = kindWords(result);
    return result.newest > 1 ? `${words} · ${tr.results.version(result.version)}` : words;
}

export function ResultChip({ result, open }: { result: ResultView; open: OpenResult }) {
    return (
        <button type="button" class="k-rs-chip" onClick={() => open(result.id, versionOf(result))}>
            <span class="k-rs-thumb" aria-hidden="true">
                <Small result={result} place="thumb" />
            </span>
            <span class="k-rs-words">
                <b>{result.title}</b>
                <small>{resultWords(result)}</small>
            </span>
        </button>
    );
}

export function ResultChips({ results, open }: { results: ResultView[]; open: OpenResult }) {
    if (results.length === 0) return null;
    return (
        <div class="k-rs-chips">
            {results.map((result) => (
                <ResultChip key={`${result.id}/${result.version}`} result={result} open={open} />
            ))}
        </div>
    );
}

export function ResultCard({ result, open }: { result: ResultView; open: OpenResult }) {
    return (
        <button type="button" class="k-rs-card" onClick={() => open(result.id, versionOf(result))}>
            <span class="k-rs-pic" aria-hidden="true">
                <Small result={result} place="card" />
            </span>
            <b>
                {result.fresh && <i class="k-tk-new" role="img" aria-label={tr.results.fresh} title={tr.results.fresh} />}
                {result.title}
            </b>
            <small>{resultWords(result)}</small>
        </button>
    );
}

/**
 * What a person's words are about: the result by its name and the place shown in it. In the talk of that very result
 * (`here`) only the place is said. A result that is gone has no name, and nothing opens.
 */
export function AboutChip({ about, here, open }: { about: AboutView; here?: boolean; open?: OpenResult }) {
    const name = here ? '' : (about.title ?? '');
    const words = [name, about.place].filter(Boolean).join(', ');
    if (!words) return null;
    const Icon = name && about.kind ? kindIcon({ kind: about.kind }) : KSpot;
    const inner = (
        <>
            <Icon size={13} />
            <span>{words}</span>
        </>
    );
    if (!open || !name) return <span class="k-tk-about">{inner}</span>;
    return (
        <button type="button" class="k-tk-about" onClick={() => open(about.result, about.version)}>
            {inner}
        </button>
    );
}

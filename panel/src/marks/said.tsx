// Marks in the bubble of the message they went with (docs/plans/file-marks.md, section 4): the general words, the first
// of them with their pictures, and a way to the rest. They change in place while the work goes.

import { useState } from 'preact/hooks';

import { tr } from '../i18n';
import { StateSign, SentRow } from './list';
import type { Draft, MarkOfResult, MarkView } from './model';
import { DraftShot } from './shot';
import { placeWords } from './words';

/** More than this many show the first ones alone. */
const ALL = 5;
const FIRST = 3;

function Rest({ more, onMore }: { more: number; onMore: () => void }) {
    if (more <= 0) return null;
    return (
        <button type="button" class="k-mk-go k-mk-rest" onClick={onMore}>
            {tr.marks.more(more)}
        </button>
    );
}

/** Of a written line. `open`: a mark on its thing. */
export function SaidMarks({ line, marks, open }: { line: number; marks: MarkView[]; open: (mark: MarkOfResult) => void }) {
    const [whole, setWhole] = useState(false);
    const shown = whole || marks.length <= ALL ? marks : marks.slice(0, FIRST);
    const named = new Set(marks.map((mark) => mark.result)).size > 1;
    return (
        <div class="k-mk-said">
            {shown.map((mark) => {
                const own = { ...mark, line };
                return (
                    <div key={`${mark.answer ?? ''}/${mark.n}`} class="k-mk-row">
                        <SentRow mark={own} named={named} onPress={() => open(own)} />
                        <StateSign state={mark.state} />
                    </div>
                );
            })}
            <Rest more={marks.length - shown.length} onMore={() => setWhole(true)} />
        </div>
    );
}

/** What was just sent and the hub has not written yet. */
export function GoingMarks({ marks }: { marks: Array<{ n: number; draft: Draft }> }) {
    const shown = marks.length <= ALL ? marks : marks.slice(0, FIRST);
    const named = new Set(marks.map(({ draft }) => draft.result)).size > 1;
    return (
        <div class="k-mk-said">
            {shown.map(({ n, draft }) => (
                <div key={draft.key} class="k-mk-row">
                    <div class="k-mk-go">
                        <span class="k-mk-num">{n}</span>
                        <DraftShot of={draft.key} />
                        <span class="k-mk-t">
                            <b>{draft.words}</b>
                            <small>{[named && draft.title, placeWords(draft.place) ?? (draft.place ? '' : tr.marks.whole)].filter(Boolean).join(' · ')}</small>
                        </span>
                    </div>
                </div>
            ))}
            {marks.length > shown.length && <p class="k-mk-rest">{tr.marks.more(marks.length - shown.length)}</p>}
        </div>
    );
}

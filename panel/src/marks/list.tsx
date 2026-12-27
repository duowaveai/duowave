// The marks as a list: those that wait to be sent, then what was sent, each with what became of it
// (docs/plans/file-marks.md, section 2).

import { useEffect, useRef } from 'preact/hooks';

import { tr } from '../i18n';
import { KCheck, KClose } from '../kit/icons';
import { keyOf, type Draft, type MarkOfResult, type MarkState } from './model';
import { DraftShot, SentShot } from './shot';
import { answerWords, placeWords } from './words';

/** What became of a sent one, as a sign. */
export function StateSign({ state }: { state: MarkState }) {
    const words = tr.marks.states[state];
    return (
        <span class={`k-mk-state is-${state}`} title={words}>
            {state === 'done' ? <KCheck size={16} /> : state === 'asks' ? '?' : state === 'left' ? '–' : <i />}
            <span class="k-hide">{words}</span>
        </span>
    );
}

export function MarkList({
    drafts,
    sent,
    result,
    now,
    onDraft,
    onDrop,
    onSent,
    empty,
}: {
    /** With the numbers they will get. */
    drafts: Array<{ n: number; draft: Draft }>;
    sent: MarkOfResult[];
    /** The thing on the screen. */
    result: string;
    now: string | null;
    onDraft: (draft: Draft) => void;
    onDrop: (draft: Draft) => void;
    onSent: (mark: MarkOfResult) => void;
    empty: string;
}) {
    const t = tr.marks;
    const list = useRef<HTMLDivElement>(null);
    // The one looked at is seen in its list; so is a new one, at the end.
    useEffect(() => {
        list.current?.querySelector('.is-now')?.scrollIntoView({ block: 'nearest' });
    }, [now]);
    // The newest message first, its marks by their numbers; an answer to a question stands at the question.
    const messages = [...new Set(sent.map((mark) => mark.line))].sort((one, two) => two - one);
    const own = messages.flatMap((line) => sent.filter((mark) => mark.line === line && mark.answer === undefined).sort((one, two) => one.n - two.n));
    const several = new Set(drafts.map(({ draft }) => draft.result)).size > 1 || drafts.some(({ draft }) => draft.result !== result);
    let last = '';
    if (drafts.length === 0 && own.length === 0) return <p class="k-chat-system k-mk-none">{empty}</p>;
    return (
        <div class="k-chat-scroll k-mk-list" ref={list}>
            {drafts.length > 0 && (
                <>
                    {own.length > 0 && <h3 class="k-mk-h">{t.waiting}</h3>}
                    <ol class="k-mk-rows">
                        {drafts.map(({ n, draft }) => {
                            const head = several && draft.result !== last ? draft.title : null;
                            last = draft.result;
                            return (
                                <>
                                    {head && (
                                        <li key={`of-${draft.result}`} class="k-mk-of">
                                            {head}
                                        </li>
                                    )}
                                    <li key={draft.key} class={`k-mk-row${draft.key === now ? ' is-now' : ''}`}>
                                        <button type="button" class="k-mk-go" onClick={() => onDraft(draft)}>
                                            <span class="k-mk-num">{n}</span>
                                            <DraftShot of={draft.key} />
                                            <span class="k-mk-t">
                                                <b>{draft.words}</b>
                                                <small>{placeWords(draft.place) ?? (draft.place ? '' : draft.answer === undefined ? t.whole : t.answerOf(draft.answer))}</small>
                                            </span>
                                        </button>
                                        <button type="button" class="k-mk-x" aria-label={t.drop(n)} title={t.drop(n)} onClick={() => onDrop(draft)}>
                                            <KClose size={14} />
                                        </button>
                                    </li>
                                </>
                            );
                        })}
                    </ol>
                </>
            )}
            {own.length > 0 && (
                <>
                    {drafts.length > 0 && <h3 class="k-mk-h">{t.sent}</h3>}
                    <ol class="k-mk-rows">
                        {own.map((mark) => {
                            const key = keyOf(mark.line, mark.n);
                            return (
                                <li key={key} class={`k-mk-row${key === now ? ' is-now' : ''}`}>
                                    <SentRow mark={mark} onPress={() => onSent(mark)} />
                                    <StateSign state={mark.state} />
                                </li>
                            );
                        })}
                    </ol>
                </>
            )}
        </div>
    );
}

/** A sent one as a row: its number, its picture, its words and where it is, or what was said of it. */
export function SentRow({ mark, named, onPress }: { mark: MarkOfResult; named?: boolean; onPress: () => void }) {
    const place = mark.where ?? (mark.place ? '' : mark.answer === undefined ? tr.marks.whole : tr.marks.answerOf(mark.answer));
    const told = mark.state === 'asks' || mark.state === 'left' ? answerWords(mark) : '';
    return (
        <button type="button" class="k-mk-go" onClick={onPress}>
            <span class="k-mk-num">{mark.n}</span>
            {mark.small && <SentShot line={mark.line} n={mark.n} />}
            <span class="k-mk-t">
                <b>{mark.words}</b>
                <small>{[named ? mark.title : '', place, told].filter(Boolean).join(' · ')}</small>
            </span>
        </button>
    );
}

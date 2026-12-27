// The marks of an opened result: what its window shows of them, and what its line does with them
// (docs/plans/file-marks.md, section 2). The rules are the module's (marks/); here they meet the talk they go to.

import type { ComponentChildren } from 'preact';

import type { ResultOpened, TalkAt } from '../api';
import { useSendMarks } from '../chat/marks';
import { useOpenResult } from '../chat/open';
import { tr } from '../i18n';
import { LeadNumber, LeadPlace, LookedCard, MarksBar } from '../marks/bar';
import { draftsOf, talkOf, useDrafts } from '../marks/drafts';
import { useMarking, type Marking } from '../marks/gather';
import { MarkList } from '../marks/list';
import { numbered, type Draft, type MarkOfResult, type MarkPlace } from '../marks/model';
import { placeWords } from '../marks/words';
import { usePanel } from '../shell/context';

/** What the line at the bottom does while marks are made (`TalkLine` in screens/chat.tsx). */
export interface LineMarks {
    /** Its words become a mark: Enter puts them into the list and sends nothing. */
    on: boolean;
    /** In place of «+». */
    lead?: ComponentChildren;
    placeholder: string;
    label: string;
    /** The place just shown: the words are typed right after it. */
    place?: MarkPlace;
    /** The words of the mark being changed. */
    fill?: { key: string; text: string };
    /** Takes the words; what it says when it cannot. */
    take: (words: string) => string | null;
    /** The first letter was typed. */
    typing: () => void;
    /** Over the line. `words`: what stands in the field, `clear`: it went along. */
    bar?: (words: string, clear: () => void) => ComponentChildren;
}

export interface OpenedMarks {
    marking: Marking;
    line: LineMarks;
    list: ComponentChildren;
    count: number;
}

const problemWords = (problem: 'many' | 'long' | 'all' | null): string | null => problem && tr.marks.noRoom[problem];

export function useOpenedMarks({ view, open, onList, listed, onSent }: { view: ResultOpened; open: (version: number) => void; onList: () => void; listed: boolean; onSent: () => void }): OpenedMarks {
    const t = tr.marks;
    const panel = usePanel();
    const openResult = useOpenResult(tr.results.backAll);
    const { result, task } = view;
    const at: TalkAt = { thread: result.project?.id, task: task?.id };
    const talk = talkOf({ task: task?.id, thread: result.project?.id });
    const asked = panel.link.query.mark;
    // As the hub says it of a mark: a file opens by its look, anything else is what it is.
    const look = (result.kind === 'file' && result.file?.look) || result.kind;
    const marking = useMarking({
        thing: { result: result.id, version: result.version, title: result.title, look },
        sent: view.marks,
        next: view.next,
        talk,
        asked: { on: view.can.mark && (asked === '1' || draftsOf(talk).some((one) => one.key === asked)), key: asked && asked !== '1' ? asked : undefined },
        go: open,
    });
    const { busy, send } = useSendMarks(talk, at);
    const { draft, mark, place, whole } = marking;
    const asks = mark?.state === 'asks' && view.can.mark ? mark : undefined;
    const sendAll = (words: string) => {
        marking.stop();
        void send(numbered(draftsOf(talk), view.next), words).then((key) => key !== null && onSent());
    };
    const answer = (question: MarkOfResult, words: string) => {
        if (marking.answer(question, words).ready) sendAll('');
    };
    const sent = (one: MarkOfResult) => marking.look(`${one.line}.${one.n}`);
    const lead = (): ComponentChildren => {
        if (asks) return <LeadNumber n={asks.n} />;
        if (draft) return <LeadNumber n={draft.n} now />;
        return <LeadPlace seconds={marking.timed ? marking.layer.seconds : undefined} place={place ? (placeWords(place) ?? '') : undefined} whole={whole} onPress={marking.turn} />;
    };
    return {
        marking,
        count: view.marks.filter((one) => one.answer === undefined).length + marking.drafts.length,
        line: {
            on: (marking.on && view.can.mark) || !!asks,
            lead: lead(),
            placeholder: asks ? t.answer : draft ? t.change : place ? t.here : whole || !marking.placed ? t.toWhole : (t.show[look] ?? t.toWhole),
            label: asks ? t.answer : t.fresh,
            place,
            fill: draft && draft.draft.result === result.id ? { key: draft.draft.key, text: draft.draft.words } : undefined,
            take: (words) => {
                if (asks) {
                    answer(asks, words);
                    return null;
                }
                return problemWords(marking.take(words));
            },
            typing: marking.typing,
            bar: (words, clear) => (
                <>
                    {mark && (
                        <LookedCard
                            key={`${mark.line}.${mark.n}`}
                            mark={mark}
                            seen={result.version}
                            answered={marking.drafts.find((one) => one.draft.answer === mark.n)?.draft.words}
                            onVersion={open}
                            onAnswer={(option) => answer(mark, option)}
                            onClose={() => marking.look(null)}
                        />
                    )}
                    <MarksBar
                        drafts={marking.drafts.map((one) => one.draft)}
                        busy={busy}
                        open={listed}
                        onList={onList}
                        onSend={() => {
                            // Words still in the field are a mark while marks are made, and else they go along.
                            const mine = words.trim();
                            const makes = marking.on && !!mine;
                            if (makes && marking.take(mine)) return;
                            clear();
                            sendAll(makes ? '' : mine);
                        }}
                    />
                </>
            ),
        },
        list: (
            <MarkList
                drafts={marking.drafts}
                sent={view.marks}
                result={result.id}
                now={marking.layer.now}
                empty={view.can.mark ? t.empty : t.none}
                onDrop={marking.drop}
                onDraft={(one: Draft) => (one.result === result.id ? marking.look(one.key) : openResult(one.result, one.version, one.key))}
                onSent={sent}
            />
        ),
    };
}

/** The list of a talk outside an opened result: how many wait, and the press that sends them. */
export function WaitingMarks({ at, words, clear, onSent }: { at: Pick<TalkAt, 'thread' | 'task'>; words: string; clear: () => void; onSent?: (key: number) => void }) {
    const talk = talkOf(at);
    const drafts = useDrafts(talk);
    const openResult = useOpenResult(tr.one.generalChat);
    const { busy, send } = useSendMarks(talk, at);
    if (drafts.length === 0) return null;
    return (
        <MarksBar
            drafts={drafts}
            busy={busy}
            onList={() => openResult(drafts[0].result, drafts[0].version, '1')}
            onSend={() => {
                clear();
                void send(numbered(drafts), words.trim()).then((key) => key !== null && onSent?.(key));
            }}
        />
    );
}

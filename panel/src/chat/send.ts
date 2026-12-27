// Набранное в строке чата (docs/plans/own-agent/home-agent.md, этап 6): фраза встаёт в разговор сразу, ответ растёт по
// фразам, пока шлюз его пишет (`POST /api/v1/talk`, поток событий), — а когда шлюз запишет обе строки в чат
// (`talk.changed`), их место занимают настоящие. Ответ на набранное не звучит: его читают.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, talk, type AboutView, type Doing, type ResultView, type TalkAt, type TalkTurn } from '../api';
import { giveBack, letGoShots, takeDrafts } from '../marks/drafts';
import type { Draft, MarkSent } from '../marks/model';
import { letGoShown, type Taken } from './attach';
import { doingOfTool } from './doing';
import { doneAnswer, withInstead, withPhrase } from './joined';
import { showHere } from './private';
import { noteTalkChange, onPhone } from './state';

export interface Pending {
    key: number;
    /** Проект; нет — общий чат. */
    thread?: string;
    /** Said inside a task: it stands in the task's talk, not in the chat. */
    task?: string;
    /** The result it points at, for the bubble's chip. */
    about?: AboutView;
    text: string;
    /** The marks it carries, with the numbers they will get. */
    marks?: SentMarks['drafts'];
    /** Файлы сообщения: миниатюры под словами, пока шлюз не запишет строку. */
    files?: Taken['shown'];
    answer: string;
    state: 'going' | 'done' | 'failed';
    error?: string;
    at: number;
    /** «Ответить быстро» прислал фразу снова: её строка уже в чате, показывается только ответ. */
    again?: boolean;
    /**
     * What is done now, for the live line (screens/live-line.tsx): «Думаю» from the first moment, none while the words
     * said so far are the newest.
     */
    doing?: Doing;
    /** The answer has private words: on this screen (`shown`), or only their line in their place. */
    private?: { shown: boolean };
    /** The pictures beside those words. */
    things?: ResultView[];
}

let pending: Pending[] = [];
let next = 1;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** Сколько набранная строка ждёт, пока шлюз запишет её в чат. */
const KEEP_MS = 6_000;

function drop(item: Pending): void {
    pending = pending.filter((known) => known !== item);
    if (item.files) letGoShown(item.files);
    if (item.marks && item.state === 'done') letGoShots(item.marks.map(({ draft }) => draft));
    tell();
}

// ─── «Стоп» ─────────────────────────────────────────────────────────────────────────────────

/** An answer that is being made: its stream, and what its line gets back when it is given up with nothing said. */
interface Going {
    stream: AbortController;
    /** The hub's name of the phrase, once it said it. */
    request: string;
    typed?: string;
    files: File[];
    marks?: SentMarks;
}

/** The marks of a phrase: as they go, and as they stood in the list of `talk`. */
export interface SentMarks {
    talk: string;
    sent: MarkSent[];
    drafts: Array<{ n: number; draft: Draft }>;
}

/** What was not sent after all stands in its list again. */
const returnMarks = (marks: SentMarks): void =>
    giveBack(
        marks.talk,
        marks.drafts.map(({ draft }) => draft),
    );

const goings = new Map<number, Going>();
/** How long the hub gets to write down that a task had begun by a phrase given up. */
const WRITTEN_MS = 700;

/** What a phrase given up before a word was said leaves to its line. */
export interface GivenUp {
    text: string;
    files: File[];
    /** A task had begun by it after all: the phrase stands in the chat, and nothing is to be sent again. */
    begun: Promise<boolean>;
}

/**
 * «Стоп»: the answer's stream is closed, and the hub stops the model. What was said stays: the hub writes it down as cut
 * short. With nothing said the chat keeps no line of the phrase, so its words go back to the line they were typed in
 * (docs/plans/phone-tasks/README.md, section 5a). A task it began goes on.
 */
export function stopAnswer(key: number): GivenUp | null {
    const item = pending.find((known) => known.key === key);
    const going = goings.get(key);
    if (!item || !going || item.state !== 'going') return null;
    goings.delete(key);
    going.stream.abort();
    if (item.answer || item.things) {
        item.state = 'done';
        item.doing = undefined;
        pending = [...pending];
        tell();
        window.setTimeout(() => drop(item), KEEP_MS);
        return null;
    }
    drop(item);
    const { marks } = going;
    if (marks) returnMarks(marks);
    const begun = wasWritten(item, going.request);
    void begun.then((written) => {
        if (!written) return;
        // They did go: the agent has them.
        if (marks)
            takeDrafts(
                marks.talk,
                marks.drafts.map(({ draft }) => draft.key),
            );
        noteTalkChange('talk.changed');
    });
    return going.typed === undefined ? null : { text: going.typed, files: going.files, begun };
}

/** Whether the hub has a line of this phrase. */
async function wasWritten(item: Pending, request: string): Promise<boolean> {
    if (!request) return false;
    await new Promise((resolve) => window.setTimeout(resolve, WRITTEN_MS));
    try {
        const { lines } = await (item.task ? api.taskTalk(item.task) : api.talkLines(item.thread ?? 'main'));
        return lines.some((line) => line.request === request);
    } catch {
        return false;
    }
}

/** What a line is sent with besides its words. */
export interface Sent {
    /** The files added at the line (docs/plans/chat-attach.md). */
    taken?: Taken;
    /** Marks on things (chat/marks.ts): the words may be none then. */
    marks?: SentMarks;
    /** The phrase stands in the talk already: only its answer is shown. */
    again?: boolean;
    /** The result's name and kind, for the chip in the bubble. */
    named?: Pick<AboutView, 'title' | 'kind'>;
    /**
     * The words as they stood in the line's field: given up with nothing said, they go back there. None: nobody typed
     * them, they came from a button or a window, and the hub never takes them for a yes to a dangerous question.
     */
    typed?: string;
}

/** Words of a line go where the line stands: the general chat, a project, a task, a result of it. */
export function sendLine(text: string, at: TalkAt = {}, { taken, marks, again, named, typed }: Sent = {}): number {
    const files = taken && taken.files.length > 0 ? taken : undefined;
    const item: Pending = { key: next++, thread: at.thread, task: at.task, about: shownAbout(at, named), text, marks: marks?.drafts, files: files?.shown, answer: '', state: 'going', at: Date.now(), again, doing: { kind: 'think' } };
    const going: Going = { stream: new AbortController(), request: '', typed, files: taken?.again ?? [], marks };
    goings.set(item.key, going);
    pending = [...pending, item];
    tell();
    const change = (apply: (item: Pending) => void) => {
        apply(item);
        pending = [...pending];
        tell();
    };
    // In the hub's window on a second computer the line goes to the hub alone (`hubOnly`, api.ts `homeFetch`).
    const turn: TalkTurn = { text, via: 'text', ...at, marks: marks?.sent, from: onPhone() ? 'phone' : undefined, files: files?.files, given: files?.given.length ? files.given : undefined, ready: typed === undefined || undefined };
    /** The hub tells `doing`: its `tool` says the same in the old way. */
    let tells = false;
    const fail = (words: string) => {
        // The words of a phrase that failed are seen in its bubble; a list of marks goes back to where it was made.
        if (marks && item.state === 'going' && !item.answer) returnMarks(marks);
        change((item) => ((item.state = 'failed'), (item.error = words), marks && (item.marks = undefined)));
    };
    /** Private words nobody may see here: their line stands already. */
    const unseen = () => !!item.private && !item.private.shown;
    talk(turn, (event) => {
        if (going.stream.signal.aborted) return;
        if (event.type === 'start') going.request = event.request;
        if (event.type === 'private')
            change((item) => {
                item.private = { shown: !!event.shown };
                if (!event.shown) item.answer = withInstead(item.answer, event.instead);
            });
        if (event.type === 'given') change((item) => (item.things = [...(item.things ?? []), ...event.things]));
        if (event.type === 'phrase' && !unseen()) change((item) => ((item.answer = withPhrase(item.answer, event.text, event.written)), (item.doing = undefined)));
        // The answer's details: shown, not said (the voice says its first part).
        if (event.type === 'details' && !unseen()) change((item) => ((item.answer = withPhrase(item.answer, '', event.written)), (item.doing = undefined)));
        if (event.type === 'tool' && !tells) change((item) => (item.doing = doingOfTool(event)));
        if (event.type === 'doing') {
            tells = true;
            change((item) => (item.doing = { kind: event.kind, site: event.site, name: event.name }));
        }
        if (event.type === 'done') {
            change((item) => {
                item.state = 'done';
                item.doing = undefined;
                // The hub's own words of a private answer are its line: what came is what this screen shows.
                if (item.private?.shown && going.request) showHere(going.request, item.answer, item.things);
                else item.answer = doneAnswer(item.answer, event.said, event.written);
            });
            noteTalkChange('talk.changed');
            window.setTimeout(() => drop(item), KEEP_MS);
        }
        if (event.type === 'error') fail(event.message);
    }, going.stream.signal, true)
        // A stream that ended with no word of its end was cut on the way.
        .then(() => item.state === 'going' && !going.stream.signal.aborted && Promise.reject(new TypeError('the stream was cut')))
        .catch((error) => !going.stream.signal.aborted && fail(problemOf(error)))
        .finally(() => goings.delete(item.key));
    return item.key;
}

const shownAbout = (at: TalkAt, named?: Sent['named']): AboutView | undefined =>
    at.about && { result: at.about.result, version: at.about.version, place: at.about.place?.text, title: '', ...named };

/** What was said here and the gateway has not written yet: in this task, or in this chat outside every task. */
export function usePending(at: Pick<TalkAt, 'thread' | 'task'>): Pending[] {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return pending.filter((item) => (at.task ? item.task === at.task : !item.task && item.thread === at.thread));
}

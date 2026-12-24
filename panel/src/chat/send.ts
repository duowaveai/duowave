// Набранное в строке чата (docs/plans/own-agent/home-agent.md, этап 6): фраза встаёт в разговор сразу, ответ растёт по
// фразам, пока шлюз его пишет (`POST /api/v1/talk`, поток событий), — а когда шлюз запишет обе строки в чат
// (`talk.changed`), их место занимают настоящие. Ответ на набранное не звучит: его читают.

import { useEffect, useState } from 'preact/hooks';

import { problemOf, talk, type AboutView, type TalkAt, type TalkTurn } from '../api';
import { letGoShown, type Taken } from './attach';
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
    /** Файлы сообщения: миниатюры под словами, пока шлюз не запишет строку. */
    files?: Taken['shown'];
    answer: string;
    state: 'going' | 'done' | 'failed';
    error?: string;
    at: number;
    /** «Ответить быстро» прислал фразу снова: её строка уже в чате, показывается только ответ. */
    again?: boolean;
    /**
     * The tool the answer called last, by its name for people (none: a tool with no name, «Смотрю…»): it stands beside
     * the dots while there are no words yet.
     */
    tool?: { name?: string };
    /** The answer has private words: on this screen (`shown`), or only their line in their place. */
    private?: { shown: boolean };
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
    tell();
}

/** What a line is sent with besides its words. */
export interface Sent {
    /** The files added at the line (docs/plans/chat-attach.md). */
    taken?: Taken;
    /** The phrase stands in the talk already: only its answer is shown. */
    again?: boolean;
    /** The result's name and kind, for the chip in the bubble. */
    named?: Pick<AboutView, 'title' | 'kind'>;
}

/** Words of a line go where the line stands: the general chat, a project, a task, a result of it. */
export function sendLine(text: string, at: TalkAt = {}, { taken, again, named }: Sent = {}): number {
    const files = taken && taken.files.length > 0 ? taken : undefined;
    const item: Pending = { key: next++, thread: at.thread, task: at.task, about: shownAbout(at, named), text, files: files?.shown, answer: '', state: 'going', at: Date.now(), again };
    pending = [...pending, item];
    tell();
    const change = (apply: (item: Pending) => void) => {
        apply(item);
        pending = [...pending];
        tell();
    };
    // In the hub's window on a second computer the line goes to the hub alone (`hubOnly`, api.ts `homeFetch`).
    const turn: TalkTurn = { text, via: 'text', ...at, from: onPhone() ? 'phone' : undefined, files: files?.files, given: files?.given.length ? files.given : undefined };
    let request = '';
    /** Private words nobody may see here: their line stands already. */
    const unseen = () => !!item.private && !item.private.shown;
    talk(turn, (event) => {
        if (event.type === 'start') request = event.request;
        if (event.type === 'private')
            change((item) => {
                item.private = { shown: !!event.shown };
                if (!event.shown) item.answer = withInstead(item.answer, event.instead);
            });
        if (event.type === 'phrase' && !unseen()) change((item) => (item.answer = withPhrase(item.answer, event.text, event.written)));
        // The answer's details: shown, not said (the voice says its first part).
        if (event.type === 'details' && !unseen()) change((item) => (item.answer = withPhrase(item.answer, '', event.written)));
        if (event.type === 'tool') change((item) => (item.tool = { name: event.name }));
        if (event.type === 'done') {
            change((item) => {
                item.state = 'done';
                // The hub's own words of a private answer are its line: what came is what this screen shows.
                if (item.private?.shown && request) showHere(request, item.answer);
                else item.answer = doneAnswer(item.answer, event.said, event.written);
            });
            noteTalkChange('talk.changed');
            window.setTimeout(() => drop(item), KEEP_MS);
        }
        if (event.type === 'error') change((item) => ((item.state = 'failed'), (item.error = event.message)));
    }, undefined, true).catch((error) => change((item) => ((item.state = 'failed'), (item.error = problemOf(error)))));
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

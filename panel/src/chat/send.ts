// Набранное в строке чата (docs/plans/own-agent/home-agent.md, этап 6): фраза встаёт в разговор сразу, ответ растёт по
// фразам, пока шлюз его пишет (`POST /api/v1/talk`, поток событий), — а когда шлюз запишет обе строки в чат
// (`talk.changed`), их место занимают настоящие. Ответ на набранное не звучит: его читают.

import { useEffect, useState } from 'preact/hooks';

import { problemOf, talk, type TalkTurn } from '../api';
import { letGoShown, type Taken } from './attach';
import { doneAnswer, withPhrase } from './joined';
import { noteTalkChange, onPhone } from './state';

export interface Pending {
    key: number;
    /** Проект; нет — общий чат. */
    thread?: string;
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

/** Фраза из строки чата: в общий чат или в проект; с файлами, добавленными у строки (docs/plans/chat-attach.md). */
export function sendLine(text: string, thread?: string, taken?: Taken, again?: boolean): void {
    const files = taken && taken.files.length > 0 ? taken : undefined;
    const item: Pending = { key: next++, thread, text, files: files?.shown, answer: '', state: 'going', at: Date.now(), again };
    pending = [...pending, item];
    tell();
    const change = (apply: (item: Pending) => void) => {
        apply(item);
        pending = [...pending];
        tell();
    };
    // In the hub's window on a second computer the line goes to the hub alone (`hubOnly`, api.ts `homeFetch`).
    const turn: TalkTurn = { text, via: 'text', thread, from: onPhone() ? 'phone' : undefined, files: files?.files, given: files?.given.length ? files.given : undefined };
    talk(turn, (event) => {
        if (event.type === 'phrase') change((item) => (item.answer = withPhrase(item.answer, event.text, event.written)));
        // The answer's details: shown, not said (the voice says its first part).
        if (event.type === 'details') change((item) => (item.answer = withPhrase(item.answer, '', event.written)));
        if (event.type === 'tool') change((item) => (item.tool = { name: event.name }));
        if (event.type === 'done') {
            change((item) => {
                item.state = 'done';
                item.answer = doneAnswer(item.answer, event.said, event.written);
            });
            noteTalkChange('talk.changed');
            window.setTimeout(() => drop(item), KEEP_MS);
        }
        if (event.type === 'error') change((item) => ((item.state = 'failed'), (item.error = event.message)));
    }, undefined, true).catch((error) => change((item) => ((item.state = 'failed'), (item.error = problemOf(error)))));
}

/** Набранное в этот чат, что шлюз ещё не записал. */
export function usePending(thread?: string): Pending[] {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return pending.filter((item) => item.thread === thread);
}

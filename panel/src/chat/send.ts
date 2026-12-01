// Набранное в строке чата (docs/plans/own-agent/home-agent.md, этап 6): фраза встаёт в разговор сразу, ответ растёт по
// фразам, пока шлюз его пишет (`POST /api/v1/talk`, поток событий), — а когда шлюз запишет обе строки в чат
// (`talk.changed`), их место занимают настоящие. Ответ на набранное не звучит: его читают.

import { useEffect, useState } from 'preact/hooks';

import { problemOf, talk } from '../api';
import { noteTalkChange, onPhone } from './state';

export interface Pending {
    key: number;
    /** Проект; нет — общий чат. */
    thread?: string;
    text: string;
    answer: string;
    state: 'going' | 'done' | 'failed';
    error?: string;
    at: number;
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
    tell();
}

/** Фраза из строки чата: в общий чат или в проект. */
export function sendLine(text: string, thread?: string): void {
    const item: Pending = { key: next++, thread, text, answer: '', state: 'going', at: Date.now() };
    pending = [...pending, item];
    tell();
    const change = (apply: (item: Pending) => void) => {
        apply(item);
        pending = [...pending];
        tell();
    };
    talk({ text, via: 'text', thread, from: onPhone() ? 'phone' : undefined }, (event) => {
        if (event.type === 'phrase') change((item) => (item.answer = item.answer ? `${item.answer} ${event.text}` : event.text));
        if (event.type === 'done') {
            change((item) => {
                item.state = 'done';
                if (event.said) item.answer = event.said;
            });
            noteTalkChange('talk.changed');
            window.setTimeout(() => drop(item), KEEP_MS);
        }
        if (event.type === 'error') change((item) => ((item.state = 'failed'), (item.error = event.message)));
    }).catch((error) => change((item) => ((item.state = 'failed'), (item.error = problemOf(error)))));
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

// Чат пульта (docs/plans/own-agent/home-agent.md, этапы 6 и 8): три места — «Чат», «Проекты», «Стол» — и какой проект
// открыт. Живой канал говорит `talk.changed` (строка в чате, проект завели или убрали) и перемены работ: открытый чат
// перечитывается. Фраза микрофона пульта уходит в открытый проект (voice/speak.ts берёт его отсюда), и шлюз знает,
// какой проект показан (`PUT /api/v1/talk/focus`): ухо приложения говорит его фразы туда же.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';
import { runtimeOnly } from '../plugins/versions';

export type PlaceId = 'chat' | 'projects' | 'desk';

const PLACE_KEY = 'duowave-place';
const PROJECT_KEY = 'duowave-project';
/** Узкое окно и телефон: «Чат» открывается первым (решение 10). */
export const PHONE_WIDTH = '(max-width: 760px)';
/** Сколько шлюз держит проект в фокусе без нового слова пульта (chat.rs `FOCUS_MS` — 10 минут). */
const FOCUS_AGAIN_MS = 5 * 60_000;

function read(key: string): string | null {
    try {
        return localStorage.getItem(key);
    } catch {
        return null;
    }
}

function write(key: string, value: string | null): void {
    try {
        if (value === null) localStorage.removeItem(key);
        else localStorage.setItem(key, value);
    } catch {
        // приватное окно: помним до перезагрузки
    }
}

const isPlace = (value: string | null): value is PlaceId => value === 'chat' || value === 'projects' || value === 'desk';

/** Телефон или узкое окно. */
export function narrow(): boolean {
    return typeof matchMedia === 'function' && matchMedia(PHONE_WIDTH).matches;
}

/** Narrow window or phone, redrawn when the window changes width. */
export function useNarrow(): boolean {
    const [small, setSmall] = useState(narrow);
    useEffect(() => {
        if (typeof matchMedia !== 'function') return;
        const query = matchMedia(PHONE_WIDTH);
        const change = () => setSmall(query.matches);
        query.addEventListener('change', change);
        return () => query.removeEventListener('change', change);
    }, []);
    return small;
}

/** Пульт на телефоне: экран узкий и пальцевый. */
export function onPhone(): boolean {
    return narrow() && typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;
}

/**
 * Where the panel is now (docs/plans/one-interface.md, stage 2): the address is the one source, `app.tsx` tells this
 * store after every move (`notePlaceShown`). null: a place that is not the chat, a project or the desk (settings, a
 * work). The project stays remembered on this device: «Проекты» in the dock opens the last one.
 */
let place: PlaceId | null = null;
let project: string | null = read(PROJECT_KEY);
/** The project whose desk is shown (`#/apps/desk/<thread>`); null on the personal desk and elsewhere. */
let deskProject: string | null = null;
const placeListeners = new Set<() => void>();
/** The router of the panel (app.tsx): it moves to a place asked by a phrase, a card or a button. */
const requestListeners = new Set<(to: PlaceId, project: string | null) => void>();

function tell(): void {
    for (const listener of [...placeListeners]) listener();
}

/** Place now; null — another place (settings, apps list, a work). */
export function placeNow(): PlaceId | null {
    return place;
}

/** The router says where the panel is now: for the projects the open one, for the desk its project (none: personal). */
export function notePlaceShown(next: PlaceId | null, shownProject: string | null = null): void {
    const nextProject = next === 'projects' ? shownProject : project;
    const nextDesk = next === 'desk' ? shownProject : null;
    if (next === 'projects') {
        write(PROJECT_KEY, shownProject);
    }
    if (place === next && project === nextProject && deskProject === nextDesk) return;
    place = next;
    project = nextProject;
    deskProject = nextDesk;
    write(PLACE_KEY, next);
    tell();
}

/** The router listens for asked places; returns the unsubscribe. */
export function onPlaceRequest(listener: (to: PlaceId, project: string | null) => void): () => void {
    requestListeners.add(listener);
    return () => {
        requestListeners.delete(listener);
    };
}

/** Go to a place: the chat, the projects (the last open project) or the desk. */
export function goPlace(next: PlaceId): void {
    for (const listener of [...requestListeners]) listener(next, next === 'projects' ? project : null);
}

/** Go to a project's desk. */
export function goDesk(id: string): void {
    for (const listener of [...requestListeners]) listener('desk', id);
}

/** Open project (in «Проекты»); null — the list. */
export function projectNow(): string | null {
    return project;
}

/** Open a project (null — the list of projects). */
export function openProject(id: string | null): void {
    project = id;
    write(PROJECT_KEY, id);
    for (const listener of [...requestListeners]) listener('projects', id);
}

/** The place and the project, redrawn on a change. */
export function usePlace(): { place: PlaceId | null; project: string | null } {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        placeListeners.add(listener);
        return () => {
            placeListeners.delete(listener);
        };
    }, []);
    return { place, project };
}

/**
 * The chat a phrase of the panel's microphone goes to: the open project when it is on screen, the project whose desk
 * is on screen, else the general chat.
 */
export function talkThread(): string | undefined {
    if (place === 'desk') return deskProject ?? undefined;
    return place === 'projects' && project ? project : undefined;
}

// ─── Живой канал ─────────────────────────────────────────────

let version = 0;
const versionListeners = new Set<(version: number) => void>();

/**
 * Перемена, о которой сказал шлюз: чат и работы (app.tsx). Приложение поставили, убрали или вписали ему ключ — карточка
 * его работы в чате перечитывает, где оно и чего ждёт.
 */
export function noteTalkChange(name: string, change?: string | null): void {
    const packages = name === 'packages.changed' && !runtimeOnly(change ?? undefined);
    if (!packages && name !== 'talk.changed' && name !== 'work.changed' && name !== 'workshop.changed' && name !== 'client.now' && name !== 'hello') return;
    version += 1;
    for (const listener of [...versionListeners]) listener(version);
}

const askedListeners = new Set<(place: PlaceId, project?: string) => void>();

/**
 * «Показать» в пилюле поверх окон (`talk.open`, docs/plans/own-agent/result-cards.md, решение 7): окно DuoWave
 * открывается у карточки дела, в чате его проекта или в общем чате, где её строка последняя. «Открыть» у ответа с
 * окном инструмента (перемена `place`, docs/plans/mcp-apps.md, решение 1): там, где стоит окно, — `chat` или проект.
 * Телефон не прыгает: пилюля этого компьютера.
 */
export function noteTalkOpen(name: string, subject?: string | null, change?: string | null): void {
    if (name !== 'talk.open' || !subject || onPhone()) return;
    if (change === 'place') {
        if (subject === 'chat') goPlace('chat');
        else openProject(subject);
        return;
    }
    api.clientNow()
        .then((now) => {
            const card = now.sections.flatMap((section) => section.cards).find((card) => card.from.kind === 'work' && card.from.id === subject);
            if (card?.thread) openProject(card.thread.id);
            else goPlace('chat');
        })
        .catch(() => goPlace('chat'));
}

/**
 * Голос попросил место пульта (`talk.place`, src/talk/chat.rs): «открой проекты» по клавише «Сказать» или колонке —
 * то, что слышит не сам пульт. Телефон от этих фраз не прыгает: свой голос он сверяет сам (voice/phrases.ts).
 * «Открой стол кофейни» asks `desk:<thread>`: every open panel hears it, so the panel first asks the gateway for that
 * desk and goes there only when this person sees it.
 */
export function noteTalkPlace(name: string, subject?: string | null): void {
    const asked = subject ?? null;
    if (name !== 'talk.place' || !asked || onPhone()) return;
    if (asked.startsWith('desk:')) {
        const id = asked.slice('desk:'.length);
        if (!id) return;
        api.desk(`project:${id}`)
            .then(() => {
                for (const listener of [...askedListeners]) listener('desk', id);
            })
            .catch(() => undefined);
        return;
    }
    if (!isPlace(asked)) return;
    for (const listener of [...askedListeners]) listener(asked);
}

/** Слушать просьбы голоса о месте; возвращает отписку. `project` — the project whose desk was asked. */
export function onPlaceAsked(listener: (place: PlaceId, project?: string) => void): () => void {
    askedListeners.add(listener);
    return () => {
        askedListeners.delete(listener);
    };
}

/** Растёт с каждой переменой чата и работ: открытый чат перечитывается. */
export function useTalkVersion(): number {
    const [seen, setSeen] = useState(version);
    useEffect(() => {
        versionListeners.add(setSeen);
        return () => {
            versionListeners.delete(setSeen);
        };
    }, []);
    return seen;
}

/** Пока проект открыт, шлюз знает о нём: фразы уха приложения идут туда же. */
export function useProjectFocus(id: string | null): void {
    useEffect(() => {
        if (!id) return;
        const say = () => void api.talkFocus(id).catch(() => undefined);
        say();
        const timer = window.setInterval(say, FOCUS_AGAIN_MS);
        return () => {
            window.clearInterval(timer);
            void api.talkFocus(null).catch(() => undefined);
        };
    }, [id]);
}

// ─── Ключ в строке ───────────────────────────────────────────

/** Поле ключа, которое ждёт в открытом чате: набранный в строку ключ уходит в него, а не в разговор. */
let keyField: ((value: string) => void) | null = null;

export function offerKeyField(put: ((value: string) => void) | null): void {
    keyField = put;
}

/** Похоже на ключ: одно «слово» из букв, цифр и знаков ключей, длиннее 15 знаков. */
export function looksLikeKey(text: string): boolean {
    const value = text.trim();
    return value.length >= 16 && !/\s/.test(value) && /^[A-Za-z0-9_\-.:]+$/.test(value) && /\d/.test(value);
}

/** Набранное в строку ушло в поле ключа: true. */
export function intoKeyField(text: string): boolean {
    if (!keyField || !looksLikeKey(text)) return false;
    keyField(text.trim());
    return true;
}

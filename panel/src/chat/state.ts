// Чат пульта (docs/plans/own-agent/home-agent.md, этапы 6 и 8): три места — «Чат», «Проекты», «Стол» — и какой проект
// открыт. Живой канал говорит `talk.changed` (строка в чате, проект завели или убрали) и перемены работ: открытый чат
// перечитывается. Фраза микрофона пульта уходит туда, что открыто (`talkAt`: проект, задача, результат), и шлюз знает
// об этом (`PUT /api/v1/talk/focus`): ухо приложения говорит свои фразы туда же.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, type TalkAt } from '../api';
import { LOCAL_HOST } from '../local-host';
import { runtimeOnly } from '../plugins/versions';
import { appPlaceOf } from '../plugins/words';
import { askTouchSetup } from '../voice/touch';
import { seekInChat } from './focus';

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

/**
 * The router says where the panel is now: for the projects the open one, for the desk its project (none: personal).
 * The chosen project follows the person (owner, 19.12): a project's chat or desk chooses it, the general chat chooses
 * none. «Мой стол» chosen at the desk's title keeps it: «Стол» in the dock opens the chosen project's desk again.
 */
export function notePlaceShown(next: PlaceId | null, shownProject: string | null = null): void {
    const chooses = next === 'projects' || next === 'chat' || (next === 'desk' && !!shownProject);
    const nextProject = next === 'projects' || next === 'desk' ? (shownProject ?? project) : next === 'chat' ? null : project;
    const nextDesk = next === 'desk' ? shownProject : null;
    if (chooses && nextProject !== project) {
        write(PROJECT_KEY, nextProject);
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

/** The chosen project (its chat or desk shown last); null — the general chat was. */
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

// ─── Where words go ──────────────────────────────────────────
//
// One answer for every way to say something: the panel's microphone, a call, the app's own ear (docs/plans/
// task-threads.md, section 4). Every line to talk in says where its words go while it stands on screen: a chat, a task,
// a result, a regular task; a desk says its project. The one opened or touched last is where words go now. Of two drawn at once, a chat
// with its task open at its side, it is the narrower.

interface Open {
    by: object;
    at: TalkAt;
    since: number;
}

let open: Open[] = [];
let moment = 0;
let drawing = false;
const openListeners = new Set<() => void>();

/** What opens in one drawing opens at one moment, whatever order its effects run in. */
function thisMoment(): number {
    if (!drawing) {
        drawing = true;
        moment += 1;
        window.setTimeout(() => (drawing = false), 0);
    }
    return moment;
}

/** The name of a place to talk in, for what belongs to its line alone: its files, its field. */
export const placeKey = (at: TalkAt): string =>
    at.about ? `result:${at.about.result}` : at.task ? `task:${at.task}` : at.timer ? `timer:${at.timer}` : (at.thread ?? '');

const narrowness = (at: TalkAt): number => (at.about ? 2 : at.task || at.timer ? 1 : 0);

function topOf(): Open | null {
    let top: Open | null = null;
    for (const one of open) if (!top || one.since > top.since || (one.since === top.since && narrowness(one.at) >= narrowness(top.at))) top = one;
    return top;
}

/** What words said now belong to: the line opened or touched last; with none, the project whose desk is on screen. */
export function talkAt(): TalkAt {
    const top = topOf();
    if (top) return top.at;
    const thread = place === 'desk' ? deskProject : place === 'projects' ? project : null;
    return thread ? { thread } : {};
}

/** What the gateway was told last: a chat that gives way to its own task is not said to be closed in between. */
let told = '{}';
let telling = 0;
let again = 0;

function tellFocus(): void {
    const at = topOf()?.at ?? {};
    const said = JSON.stringify(at);
    if (said === told) return;
    told = said;
    window.clearInterval(again);
    const say = () => void api.talkFocus(said === '{}' ? null : at).catch(() => undefined);
    say();
    if (said !== '{}') again = window.setInterval(say, FOCUS_AGAIN_MS);
}

function setOpen(next: Open[]): void {
    open = next;
    for (const listener of [...openListeners]) listener();
    window.clearTimeout(telling);
    telling = window.setTimeout(tellFocus, 0);
}

/** This place among the open ones: whether words said now come here, and a touch that brings them here. */
export interface TalkPlace {
    here: boolean;
    touch: () => void;
}

/**
 * Words may be said here for as long as it stands on screen (null: they may not). The gateway hears of the one they go
 * to, and phrases of the app's ear go there too.
 */
export function useTalkAt(at: TalkAt | null): TalkPlace {
    const by = useRef({}).current;
    const said = JSON.stringify(at);
    const [here, setHere] = useState(false);
    useEffect(() => {
        const look = () => setHere(topOf()?.by === by);
        openListeners.add(look);
        look();
        return () => {
            openListeners.delete(look);
            setOpen(open.filter((one) => one.by !== by));
        };
    }, []);
    useEffect(() => {
        const next = JSON.parse(said) as TalkAt | null;
        const known = open.find((one) => one.by === by);
        const rest = open.filter((one) => one.by !== by);
        setOpen(next ? [...rest, { by, at: next, since: known?.since ?? thisMoment() }] : rest);
    }, [said]);
    const touch = () => {
        const known = open.find((one) => one.by === by);
        if (known && topOf() !== known) setOpen([...open.filter((one) => one !== known), { ...known, since: (moment += 1) }]);
    };
    return { here, touch };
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

/** The person looked at a task: its end and what it made are no news for them. Whether the gateway heard it. */
export const taskLooked = (task: string): Promise<boolean> =>
    api.taskSeen(task).then(
        () => {
            noteTalkChange('talk.changed');
            return true;
        },
        () => false,
    );

const askedListeners = new Set<(place: PlaceId, project?: string) => void>();

/**
 * «Показать» в пилюле поверх окон (`talk.open`, docs/plans/own-agent/result-cards.md, решение 7): окно DuoWave
 * открывается у карточки дела, в чате его проекта или в общем чате, где её строка последняя. «Открыть» у ответа с
 * окном инструмента (перемена `place`, docs/plans/mcp-apps.md, решение 1): там, где стоит окно, — `chat` или проект.
 * Телефон не прыгает: пилюля этого компьютера.
 * The chat goes to the work's own card, not only to its chat (fix 11 of docs/plans/continuous-talk-b9-fixes.md: the
 * island's «Шаги» of a ScreenWave work opened the general chat at its end): a work no longer in «Сейчас» is found by
 * its own chat (`origin.thread`).
 */
export function noteTalkOpen(name: string, subject?: string | null, change?: string | null): void {
    // A yes said aloud to a question nobody sees: the window in front on the hub's own computer goes to it. With no
    // such window the strip opens it (screens/voice-strip.tsx).
    const unseen = name === 'work.changed' && change === 'look' && LOCAL_HOST && document.hasFocus();
    if ((name !== 'talk.open' && !unseen) || !subject || onPhone()) return;
    if (change === 'place') {
        if (subject === 'chat') goPlace('chat');
        else openProject(subject);
        return;
    }
    api.clientNow()
        .then((now) => {
            const card = now.sections.flatMap((section) => section.cards).find((card) => card.from.kind === 'work' && card.from.id === subject);
            if (card) return card.thread?.id;
            return api.work(subject).then((work) => work.origin.thread);
        })
        .then((thread) => (thread ? openProject(thread) : goPlace('chat')))
        .catch(() => goPlace('chat'))
        .finally(() => seekInChat(subject));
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
    // An app's answer asked for its own page (`open`, docs/plugins/AUTHORING.md): `app:<package>[/<tab>[/<item>]]`.
    const page = appPlaceOf(asked);
    if (page) {
        for (const listener of [...appListeners]) listener(page.app, page.tab, page.item);
        return;
    }
    // The face's and the agents' `open_place` and `open_project` (docs/plans/agent-first.md, §1): a project's chat,
    // «Работы», «Мастерская», a settings page.
    if (asked.startsWith('project:')) {
        const id = asked.slice('project:'.length);
        if (id) openProject(id);
        return;
    }
    const [section, tab] = asked.split(':', 2);
    // ScreenWave's window of first steps: its page, with the window open (voice/touch.ts).
    if (section === 'settings' && tab === 'touch-setup') {
        askTouchSetup();
        for (const listener of [...goListeners]) listener('settings', 'touch');
        return;
    }
    if (section === 'works' || section === 'workshop' || section === 'settings') {
        for (const listener of [...goListeners]) listener(section, tab || undefined);
        return;
    }
    if (!isPlace(asked)) return;
    for (const listener of [...askedListeners]) listener(asked);
}

const goListeners = new Set<(section: 'works' | 'workshop' | 'settings', tab?: string) => void>();

/** Слушать просьбы открыть «Работы», «Мастерскую» или страницу настроек (`talk.place`); возвращает отписку. */
export function onGoAsked(listener: (section: 'works' | 'workshop' | 'settings', tab?: string) => void): () => void {
    goListeners.add(listener);
    return () => goListeners.delete(listener);
}

const appListeners = new Set<(app: string, tab?: string, item?: string) => void>();

/** An app asked to be opened at its page, in the answer to a person's words; returns the way to stop listening. */
export function onAppAsked(listener: (app: string, tab?: string, item?: string) => void): () => void {
    appListeners.add(listener);
    return () => {
        appListeners.delete(listener);
    };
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

/**
 * The works whose own card — with its answers, or its sheet's — an open conversation shows now (the hand check of
 * 11.12, finding 24): the strip does not ask a question over the card that asks it. By each conversation on screen.
 */
const worksShown = new Map<object, string[]>();
const shownListeners = new Set<() => void>();

/** A conversation says which works' cards it shows; null — it is gone. */
export function noteWorksShown(by: object, works: string[] | null): void {
    const before = worksShown.get(by)?.join() ?? null;
    if (works) worksShown.set(by, works);
    else worksShown.delete(by);
    if ((works?.join() ?? null) === before) return;
    for (const listener of [...shownListeners]) listener();
}

/** An open conversation shows this work's card. */
export function workShown(id: string): boolean {
    return [...worksShown.values()].some((works) => works.includes(id));
}

/** Redrawn when what the conversations show changes. */
export function useWorksShown(): (id: string) => boolean {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        shownListeners.add(listener);
        return () => {
            shownListeners.delete(listener);
        };
    }, []);
    return workShown;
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

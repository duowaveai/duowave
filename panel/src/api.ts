/**
 * Типизированный клиент шлюза: его API — /api/v1 (вход, люди, колонка, модели, подключения) и /health.
 * Ответы шлюза обёрнуты в { message, code } — снимаем обёртку. Что можно этому устройству, говорит /auth/me:
 * пульт прячет то, на что нет права, а шлюз всё равно проверяет каждое действие сам.
 */

import type { AvailabilityView, Placement } from './availability';
import type { CharacterLook } from './face/look';
import type { DeskKey } from './shell/desk-repair';
import type { WidgetSize } from './shell/widgets';
import type { CardData } from './cards/parts';
import type { Os } from './device-word';
import { withoutPages } from './cards/answers-model';
import { inPhoneApp } from './phone-app';
import type { MarkOfResult, MarkSent, MarkView } from './marks/model';
import { VIA, gw, noteAnswer, ownNow, toOwn } from './via';
import { homeLanguage, language, tr } from './i18n';

/** Ошибка шлюза: его слова из тела ответа (`message`), а нет их — код ответа. */
export class ApiError extends Error {
    constructor(
        readonly status: number,
        readonly body: string,
    ) {
        super(gatewayMessage(body) ?? tr.common.errorCode(status));
    }
}

/** Правка ждёт центр: компьютер отдаст её, когда центр вернётся. */
export class QueuedChange extends ApiError {
    constructor(body: string) {
        super(202, body);
    }
}

/** A change the pass kept for a hub that is off the line marks itself: `{ message, queued: true }` (placement/proxy.rs). */
function isQueued(text: string): boolean {
    try {
        return (JSON.parse(text) as { queued?: unknown } | null)?.queued === true;
    } catch {
        return false;
    }
}

/** Что сказал шлюз в теле ошибки: `{ message: '…' }`; не JSON или без слов — null. */
function gatewayMessage(body: string): string | null {
    try {
        const message = (JSON.parse(body) as { message?: unknown } | null)?.message;
        return typeof message === 'string' && message.trim() ? message.trim().slice(0, 300) : null;
    } catch {
        return null;
    }
}

/** Сессия пульта: токен на месяц и кто вошёл — с правами, как их назвал шлюз. */
export interface PanelSession {
    token: string;
    name: string;
    role?: Role;
    permissions?: string[];
}

export type Role = 'admin' | 'member' | 'guest';

export interface PanelUser {
    id?: string;
    name: string;
    role: Role;
}

const SESSION_KEY = 'glass-session';

/**
 * В окне колонки (via.ts) вход — тот же, что у пульта компьютера (его токен), а кто я и что мне можно — как сказал
 * шлюз колонки: это помнится только в окне, чтобы не переписать права пульта компьютера в общем хранилище.
 */
let viaSession: Omit<PanelSession, 'token'> | null = null;

/** The session of this page alone, never written down: the window that takes a result's small picture (results/shot.tsx). */
let pageSession: PanelSession | null = null;

function storedSession(): PanelSession | null {
    try {
        const raw = localStorage.getItem(SESSION_KEY);
        return raw ? (JSON.parse(raw) as PanelSession) : null;
    } catch {
        return null;
    }
}

export const sessionStore = {
    /** From now on this page asks with this key and no other. */
    only: (token: string): void => {
        pageSession = { token, name: '' };
    },
    get: (): PanelSession | null => {
        if (pageSession) return pageSession;
        const stored = storedSession();
        if (!VIA || !stored) return stored;
        return viaSession ? { ...stored, ...viaSession, token: stored.token } : stored;
    },
    set: (session: PanelSession): void => {
        if (VIA) {
            const { token: _token, ...rest } = session;
            viaSession = rest;
            return;
        }
        try {
            localStorage.setItem(SESSION_KEY, JSON.stringify(session));
        } catch {
            // приватное окно: сессия живёт до перезагрузки страницы
        }
    },
    clear: (): void => {
        // Окно колонки не выходит за пульт компьютера: вход — его.
        if (VIA) {
            viaSession = null;
            return;
        }
        try {
            localStorage.removeItem(SESSION_KEY);
        } catch {
            // нечего чистить
        }
    },
};

/**
 * Сессия снаружи (через пересылку дома) живёт месяц с последнего входа в пульт: ответ шлюза приносит свежий токен в
 * этом заголовке, если старому больше суток (docs/plans/self-host-stage3.md, 2.6).
 */
const FRESH_TOKEN = 'x-duowave-token';

function keepFreshToken(response: Response): void {
    const fresh = response.headers.get(FRESH_TOKEN);
    if (!fresh || VIA) return;
    const session = sessionStore.get();
    if (session) sessionStore.set({ ...session, token: fresh });
}

/**
 * Метка запомненного устройства для входа снаружи: с ней пароль пускает без кода 30 дней. Своя у каждого хаба, по
 * его адресу.
 */
const DEVICE_KEY = 'glass-device';

export const deviceMark = {
    get: (): string | undefined => {
        try {
            return localStorage.getItem(`${DEVICE_KEY}:${location.host}`) ?? undefined;
        } catch {
            return undefined;
        }
    },
    set: (mark: string | undefined): void => {
        try {
            if (mark) localStorage.setItem(`${DEVICE_KEY}:${location.host}`, mark);
            else localStorage.removeItem(`${DEVICE_KEY}:${location.host}`);
        } catch {
            // приватное окно: устройство не запомнится
        }
    },
};

/** Как пульт называет это устройство в списке запомненных: браузер и система («Safari · iPhone»). */
export function deviceName(): string {
    const agent = navigator.userAgent;
    const browser = /Edg\//.test(agent)
        ? 'Edge'
        : /YaBrowser\//.test(agent)
          ? 'Yandex'
          : /Firefox\//.test(agent)
            ? 'Firefox'
            : /Chrome\//.test(agent)
              ? 'Chrome'
              : /Safari\//.test(agent)
                ? 'Safari'
                : '';
    const system = /iPhone/.test(agent)
        ? 'iPhone'
        : /iPad/.test(agent)
          ? 'iPad'
          : /Android/.test(agent)
            ? 'Android'
            : /Mac OS X/.test(agent)
              ? 'Mac'
              : /Windows/.test(agent)
                ? 'Windows'
                : /Linux/.test(agent)
                  ? 'Linux'
                  : '';
    return [browser, system].filter(Boolean).join(' · ');
}

/** Есть ли у вошедшего право (по ответу /auth/me; `*` у администратора разворачивается шлюзом). */
export function can(permission: string): boolean {
    return sessionStore.get()?.permissions?.includes(permission) ?? false;
}

/**
 * Заголовки каждого запроса к шлюзу: ключ входа и язык пульта — шлюз отвечает текстами приложений на нём
 * (docs/plans/i18n.md).
 */
function authHeaders(): Record<string, string> {
    const session = sessionStore.get();
    const lang = { 'Accept-Language': language() };
    return session ? { ...lang, Authorization: `Bearer ${session.token}` } : lang;
}

/** `signal` обрывает запрос: виджет ушёл со стола, опрос начался заново (poll.ts). */
/** `keepalive` — запрос переживает уход со страницы (перезагрузку): так уходит последняя правка памяти пульта. */
async function call<T>(method: string, path: string, body?: unknown, signal?: AbortSignal, keepalive?: boolean): Promise<T> {
    // Through the pass unless the call goes to this computer itself (ownApi): only the home's answers say a copy.
    const pass = VIA && !ownNow();
    const response = await fetch(gw(path), {
        method,
        headers: { Accept: 'application/json', ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}), ...authHeaders() },
        body: body !== undefined ? JSON.stringify(body) : undefined,
        signal,
        keepalive,
    });
    if (pass && response.status !== 503) noteAnswer(response.headers.get('x-duowave-copy-at'), response.headers.get('x-duowave-away-since'));
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    keepFreshToken(response);
    // Центр не на связи: компьютер сохранил правку и отдаст её центру, когда тот вернётся (docs/plans/home-and-devices.md,
    // этап 3). Экран показывает эти слова там же, где показал бы отказ, — правка не потеряна, но и не сделана.
    if (response.status === 202 && pass) {
        const text = await response.text().catch(() => '');
        // The hub's own 202 is its answer: a voice on its way, a choice that waits for a sleeping computer.
        if (!text || isQueued(text)) throw new QueuedChange(text);
        return (JSON.parse(text) as { message: T | null }).message as T;
    }
    if (response.status === 204) return undefined as T;
    const envelope = (await response.json()) as { message: T | null };
    return envelope.message as T;
}

/**
 * Запрос к шлюзу этого компьютера мимо прохода — из окна колонки (`?via=`), где обычные запросы идут колонке. Так окно
 * колонки читает и правит запись компьютера о ней: одно имя колонки (владелец 16.11, station-name.ts).
 */
export async function ownCall<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    const response = await fetch(path, {
        method,
        headers: { Accept: 'application/json', ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}), ...authHeaders() },
        body: body !== undefined ? JSON.stringify(body) : undefined,
        signal,
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    if (response.status === 204) return undefined as T;
    const envelope = (await response.json()) as { message: T | null };
    return envelope.message as T;
}

/** Ответ колонки через проход: значение и, если колонки нет на связи, — когда снята копия, которую отдал компьютер. */
export interface StationAnswer<T> {
    value: T;
    /** Мс от эпохи; null — ответила сама колонка. */
    copyAt: number | null;
}

/** Заголовок запроса, который ждёт саму колонку (gateway/src/placement/proxy.rs, WAIT_FOR): без очереди и без копии. */
const WAIT_FOR = 'x-duowave-wait';
/** Пометка ответа на такой запрос: колонки нет на связи (не «медленно») — спросить снова через пару секунд. */
const AWAY = 'x-duowave-away';

/** Колонки (хаба) нет на связи, и запрос ждал её саму: перезапускается — спросить ещё раз. */
export class HubAway extends ApiError {}

async function stationFetch<T>(
    station: string,
    method: string,
    path: string,
    body?: unknown,
    signal?: AbortSignal,
    wait = false,
): Promise<StationAnswer<T>> {
    const response = await fetch(`/station/${encodeURIComponent(station)}${path}`, {
        method,
        headers: {
            Accept: 'application/json',
            ...(body !== undefined ? { 'Content-Type': 'application/json' } : {}),
            ...(wait ? { [WAIT_FOR]: '1' } : {}),
            ...authHeaders(),
        },
        body: body !== undefined ? JSON.stringify(body) : undefined,
        signal,
    });
    if (!response.ok) {
        const text = await response.text().catch(() => '');
        if (response.headers.get(AWAY)) throw new HubAway(response.status, text);
        throw new ApiError(response.status, text);
    }
    // Колонки нет на связи: компьютер сохранил правку и отдаст её, когда она вернётся (`{ message, queued: true }`).
    // Это не ответ колонки — значением его не отдаём (24.11: шаг «Кто отвечает» брал слова «правка сохранена» за мозг
    // колонки и падал, а «добавленный» так провайдер был без id — `providers/undefined/signin`).
    if (response.status === 202) {
        const text = await response.text().catch(() => '');
        if (isQueued(text)) throw new QueuedChange(text);
        if (!text) return { value: undefined as T, copyAt: null };
        return { value: (JSON.parse(text) as { message: T | null }).message as T, copyAt: null };
    }
    const header = response.headers.get('x-duowave-copy-at');
    const at = header ? Number(header) : NaN;
    const copyAt = Number.isFinite(at) ? at : null;
    if (response.status === 204) return { value: undefined as T, copyAt };
    const envelope = (await response.json()) as { message: T | null };
    return { value: envelope.message as T, copyAt };
}

/** A call that only the hub itself answers: through the pass neither its last copy nor «later, once it is back». */
const hubNow = async <T>(method: string, path: string, body?: unknown): Promise<T> =>
    VIA ? (await stationFetch<T>(VIA, method, path, body, undefined, true)).value : call<T>(method, path, body);

/**
 * Запрос к шлюзу колонки через проход помощника (`/station/<колонка>/…`, docs/plans/desk.md, этап 4) — из пульта
 * компьютера, а не из окна колонки: так Мастерская помощника ставит черновик на колонку.
 */
export async function stationCall<T>(station: string, method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
    return (await stationFetch<T>(station, method, path, body, signal)).value;
}

/** Сколько ждать хаб на колонке, пока он перезапускается (перенос — около 40 с; медленная сеть — дольше). */
const HUB_WAIT_MS = 3 * 60_000;
/** Как часто спрашивать его снова. */
const HUB_RETRY_MS = 2000;

/**
 * Запрос к хабу на колонке через проход, который ждёт сам хаб (первые шаги, docs/plans/home-setup-flow.md): пока хаб
 * перезапускается после переноса, проход не кладёт правку в очередь и не отдаёт копию, а говорит «нет на связи» — и
 * запрос повторяется раз в 2 с, до 3 минут. `waiting(true)` — пошло ожидание (шаг пишет «колонка перезапускается,
 * подождите»), `waiting(false)` — кончилось. Ответ — всегда самого хаба.
 */
export async function hubCall<T>(
    station: string,
    method: string,
    path: string,
    body?: unknown,
    waiting?: (on: boolean) => void,
    signal?: AbortSignal,
): Promise<T> {
    const until = Date.now() + HUB_WAIT_MS;
    let waited = false;
    try {
        for (;;) {
            try {
                return (await stationFetch<T>(station, method, path, body, signal, true)).value;
            } catch (e) {
                // Нет на связи — сам хаб (HubAway) или шлюз этого компьютера (fetch не дошёл: TypeError).
                const away = e instanceof HubAway || e instanceof TypeError;
                if (!away || signal?.aborted || Date.now() > until) throw e;
            }
            if (!waited) {
                waited = true;
                waiting?.(true);
            }
            await new Promise((done) => setTimeout(done, HUB_RETRY_MS));
        }
    } finally {
        if (waited) waiting?.(false);
    }
}

/**
 * Чтение у колонки через проход — с отметкой копии: колонки нет на связи, и компьютер отдал то, что помнит. Виджеты
 * показывают такую копию копией, а не живым ответом.
 */
export function stationRead<T>(station: string, path: string, signal?: AbortSignal): Promise<StationAnswer<T>> {
    return stationFetch<T>(station, 'GET', path, undefined, signal);
}

/**
 * Почему окно колонки (via.ts) не пускают: кончился вход пульта компьютера, колонка не узнала ключ пары (её
 * переустановили или сбросили) или проход сказал своё (компьютер с ней не связан). Окно вход не спрашивает: вход —
 * у пульта компьютера.
 */
export async function viaRefusal(): Promise<{ kind: 'signed-out' | 'pair' | 'other'; message?: string; manage?: boolean }> {
    const headers = { Accept: 'application/json', ...authHeaders() };
    try {
        const own = await fetch('/api/v1/auth/me', { headers });
        if (own.status === 401) return { kind: 'signed-out' };
        const through = await fetch(gw('/api/v1/auth/me'), { headers });
        if (through.status === 401) {
            // Связать заново (issue #11) может тот, кто управляет колонками на этом компьютере: права — из его собственного входа.
            const me = (await own.json().catch(() => null)) as { message?: { permissions?: string[] } } | null;
            return { kind: 'pair', manage: me?.message?.permissions?.includes('stations.manage') ?? false };
        }
        if (through.ok) return { kind: 'other', message: tr.common.stationAnswersAgain };
        return { kind: 'other', message: problemOf(new ApiError(through.status, await through.text().catch(() => ''))) };
    } catch {
        return { kind: 'other' };
    }
}

/**
 * Заголовки входа для билета живого канала (`POST /api/v1/live/ticket`): WebSocket заголовка не передаёт, а токену в
 * адресе не место — сокет открывается с одноразовым билетом (live.ts).
 */
export function liveHeaders(): Record<string, string> {
    return { Accept: 'application/json', ...authHeaders() };
}

/** Запись своим голосом из окна приложения — в его папку (этап 5 плана «Ленты»): имя файла и длина. */
export async function uploadAppRecording(id: string, wav: Blob): Promise<{ file: string; seconds: number }> {
    const response = await fetch(gw(`/api/v1/packages/${encodeURIComponent(id)}/recordings`), {
        method: 'POST',
        headers: { Accept: 'application/json', 'Content-Type': 'audio/wav', ...authHeaders() },
        body: wav,
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return ((await response.json()) as { message: { file: string; seconds: number } }).message;
}

/** Запись своим голосом с любого экрана пульта — в папку дома (`files/…`), от лица вошедшего: где он может класть. */
export async function uploadFolderRecording(folder: string, wav: Blob): Promise<{ file: string; seconds: number }> {
    const response = await fetch(gw(`/api/v1/recordings?${new URLSearchParams({ folder })}`), {
        method: 'POST',
        headers: { Accept: 'application/json', 'Content-Type': 'audio/wav', ...authHeaders() },
        body: wav,
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return ((await response.json()) as { message: { file: string; seconds: number } }).message;
}

/** Картинка плагина (plugins/files.rs) с ключом входа — для `useFile` в SDK пульта: `<img src>` ключа не передаёт. */
export async function fetchPluginFile(id: string, name: string): Promise<Blob> {
    return fetchAudio(`/api/v1/packages/${encodeURIComponent(id)}/files/${encodeURIComponent(name)}`);
}

/** Картинка из папки дома для карточки или окошка приложения: от его лица и за того, кто смотрит. */
export async function fetchBusPreview(app: string, address: string, size = 640): Promise<Blob> {
    const query = new URLSearchParams({ app, address, size: String(size) });
    return fetchAudio(`/api/v1/bus/preview?${query}`);
}

/**
 * A small picture of a result at one of its versions: a picture, a film's cover, a document's first page on a Mac. `at`:
 * when the version was made; the same run may write it anew, and the browser keeps an address for a day.
 */
export async function fetchResultSmall(id: string, version: number, size: number, at: number): Promise<Blob> {
    return fetchAudio(`${resultPath(id)}/small?${new URLSearchParams({ version: String(version), size: String(size), at: String(at) })}`);
}

/** The small picture of the place a mark was made at. */
export async function fetchMarkSmall(line: number, n: number): Promise<Blob> {
    return fetchAudio(`/api/v1/talk/messages/${line}/marks/${n}/small`);
}

/** A result's file as it is, of a page its first one alone. */
export async function fetchResultBytes(id: string, version: number): Promise<Blob> {
    return fetchAudio(`${resultPath(id)}/bytes?${new URLSearchParams({ version: String(version) })}`);
}

/** What the app's hidden window draws for a small picture (docs/plans/task-threads.md, section 17). */
export interface ShotGiven {
    key: string;
    result: ResultView;
    /** Of a page and of a connection's window. */
    page?: ResultPlace;
}

/** It is drawn, so many px high; there is nothing in it to look at; neither: it could not be drawn, and why. */
export interface ShotSaid {
    height?: number;
    nothing?: boolean;
    why?: string;
}

const shotPath = (key: string): string => `/api/v1/talk/shot/${encodeURIComponent(key)}`;

/** The file of the result being drawn. */
export const fetchShotBytes = (key: string): Promise<Blob> => fetchAudio(`${shotPath(key)}/bytes`);

/** A result to keep: a page of several files is one zip. */
export async function fetchResultFile(id: string, version: number): Promise<File> {
    return fetchToKeep(`${resultPath(id)}/bytes?${new URLSearchParams({ version: String(version), save: 'true' })}`);
}

/** A file of the home's folders, for this device to keep and to open with its own programs. */
export async function fetchHomeFile(address: string): Promise<File> {
    return fetchToKeep(`/api/v1/cards/file/bytes?${new URLSearchParams({ address })}`);
}

const taskPath = (id: string): string => `/api/v1/talk/tasks/${encodeURIComponent(id)}`;
const resultPath = (id: string): string => `/api/v1/talk/results/${encodeURIComponent(id)}`;
/** A computer of the home at its hub, by its entry in the list of helpers. */
const computerPath = (id: string): string => `/api/v1/helpers/${encodeURIComponent(id)}/computer`;
/** `?a=…&b=…` of what is given; nothing given: nothing. */
const queryOf = (given: Record<string, string | number | boolean | null | undefined>): string => {
    const query = new URLSearchParams();
    for (const [name, value] of Object.entries(given)) if (value !== undefined && value !== null && value !== '' && value !== false) query.set(name, String(value));
    const text = query.toString();
    return text ? `?${text}` : '';
};

/** Звук и картинки из шлюза с ключом входа: `<audio src>` и `<img src>` ключ не передают, поэтому — fetch в blob. */
async function fetchAudio(path: string): Promise<Blob> {
    const response = await fetch(gw(path), { headers: authHeaders() });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return response.blob();
}

/** A file the hub gives to keep, under the name the hub gives it. */
async function fetchToKeep(path: string): Promise<File> {
    const response = await fetch(gw(path), { headers: authHeaders() });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    const bytes = await response.blob();
    const said = response.headers.get('content-disposition') ?? '';
    const name = /filename\*=UTF-8''([^;]+)/i.exec(said)?.[1] ?? /filename="([^"]+)"/i.exec(said)?.[1] ?? 'duowave';
    return new File([bytes], decodeURIComponent(name), { type: bytes.type });
}

const get = <T>(path: string, signal?: AbortSignal) => call<T>('GET', path, undefined, signal);
const post = <T>(path: string, body: unknown = {}) => call<T>('POST', path, body);
const put = <T>(path: string, body: unknown) => call<T>('PUT', path, body);
const patch = <T>(path: string, body: unknown) => call<T>('PATCH', path, body);
const del = <T>(path: string) => call<T>('DELETE', path);
/**
 * Ухо приложения живёт у шлюза этого компьютера (docs/plans/audio-interface-3.md, «К5»): и в окне колонки (`?via=`,
 * компьютер — Турбо колонки) его зовут мимо прохода — у колонки уха нет.
 */
const ear = <T>(method: 'GET' | 'PUT' | 'POST' | 'DELETE', path: string, body?: unknown) =>
    VIA ? ownCall<T>(method, path, body) : call<T>(method, path, body);

/**
 * The same calls, to this computer's own gateway past the pass (docs/plans/one-interface-devices.md, stage D7): a
 * second computer shows the home through the pass, and its window «Этот компьютер» sets its own things here. Without
 * the pass both are the same gateway.
 */
export const ownApi: typeof api = new Proxy({} as typeof api, {
    get(_target, key) {
        const value = (api as unknown as Record<string | symbol, unknown>)[key];
        if (typeof value !== 'function') return value;
        return (...args: unknown[]) => toOwn(() => (value as (...rest: unknown[]) => unknown).apply(api, args));
    },
});

export type Executor = 'own' | 'yandex' | 'unsupported';

/** Режим колонки: Яндекс (как до шлюза), Шлюз, Свой (шлюз без Яндекса). */
export type PanelMode = 'relay' | 'gateway' | 'own';

export interface ModeView {
    mode: PanelMode;
    note: string;
    /** Чей голос выбран. */
    voice: 'yandex' | 'own';
    /** Чей звучит с режимом: в «Своём» голос Алисы уступает нашему. */
    speaking: 'yandex' | 'own';
    /** Кто выбрал режим: человек или сам шлюз (компьютер пропал). Шлюз постарше не присылает. */
    by?: 'person' | 'auto';
    /** Переход, который шлюз сделал сам: из какого режима, почему и когда. Вернётся сам, если человек не решит иначе. */
    auto?: { from: PanelMode; to: PanelMode; reason: string; at: string };
    /** «Слух Яндекса» (docs/plans/yandex-ear.md): во «Вместе» без своего слуха распознаёт Яндекс, отвечает наш мозг.
     * Шлюз постарше не присылает. */
    yandexEar?: boolean;
}

export type LlmEffort = 'low' | 'medium' | 'high' | 'xhigh' | 'max';

/** Модель для разговора — «мозг» дашборда: какая, два профиля, глубина мышления, уходит ли вопрос из дома. */
export interface BrainStatus {
    /** anthropic, openai (любой OpenAI-совместимый: Ollama, LM Studio, OpenRouter), echo для проверок, none. */
    provider: 'anthropic' | 'openai' | 'echo' | 'none';
    /** Профиль выбирает маршрутизатор на каждый вопрос; одна модель, когда оба одинаковы. */
    models: { fast: string; smart: string };
    /** Только у Claude: сколько думать до первого слова (LLM_EFFORT или выбор в пульте). */
    effort?: LlmEffort;
    cloud: boolean;
    /** Провайдер и модель каждого профиля; шлюз постарше их не присылает. */
    profiles?: { fast: BrainProfile | null; smart: BrainProfile | null };
    /** Откуда выбор: из пульта или из .env, пока в пульте ничего не выбрано. */
    source?: 'env' | 'panel';
}

export interface BrainProfile {
    provider: string;
    kind: 'anthropic' | 'openai' | 'echo' | 'none';
    title: string;
    model: string;
    cloud: boolean;
}

/** Готовый провайдер из набора шлюза или «свой». */
export interface ProviderPreset {
    id: string;
    title: string;
    description: string;
    kind: 'anthropic' | 'openai';
    baseUrl?: string;
    editableUrl: boolean;
    needsKey: boolean;
    keyUrl?: string;
    /**
     * Вход через аккаунт сервиса: кнопка «Войти через {with}» или слова сервиса (`label`, «Continue with ChatGPT»).
     * `keyless` — ключа нет вовсе, доступ — сам аккаунт (подписка ChatGPT).
     */
    signIn?: { with: string; label?: string; keyless?: boolean };
    /** Где видно и задаётся, сколько подписки может тратить DuoWave («Usage» в ChatGPT). */
    usageUrl?: string;
    fields?: Array<{ id: string; title: string; placeholder?: string }>;
    suggested?: { fast: string; smart: string; more?: string[] };
    /**
     * Its decision models (docs/plans/sense-decision-models.md): how they are asked, whether the service lists them
     * itself (`lists`) or a person names them, and `only` when it has no chat models at all (TypeSafe).
     */
    decides?: { dialect: 'systemone' | 'decisions'; only?: boolean; lists?: boolean; suggested?: string[] };
    local?: boolean;
    brand?: string;
    order: number;
}

/**
 * Начатый вход в аккаунт сервиса. `here` — пульт открыт на компьютере шлюза, браузер вернётся в шлюз сам; `code` —
 * пульт на другом устройстве, страница сервиса покажет код, его вставляют в пульт; `address` — так же, но сервис
 * возвращает только на 127.0.0.1 (ChatGPT): браузер покажет ошибку адреса, этот адрес и вставляют.
 */
export interface SignInStart {
    id: string;
    url: string;
    mode: 'here' | 'code' | 'address';
}

/** Вход провайдера, чей доступ — аккаунт (подписка ChatGPT): есть ли, чей (половина почты скрыта) и что мешает. */
export interface ProviderAccount {
    signedIn: boolean;
    who?: string;
    /** limit — лимит подписки исчерпан; signin — вход закончился или его не было. */
    problem?: 'limit' | 'signin';
}

/**
 * Доступ провайдера, как его назвал сервис (DuoWave): есть ли, тариф, до когда, и что просит последний отказ:
 * revoked — ключ отозван, model — модели нет в тарифе (оба: подключить заново); ended — доступ закончился (кабинет).
 * Лимиты — дневной, недельный, «слишком много запросов» — в `ProviderView.limit`.
 */
export interface ProviderAccess {
    active: boolean;
    /** Вид доступа, как его зовёт сервис (у DuoWave `trial` — пробная неделя); шлюз до 0.18.3 его не передаёт. */
    tier?: string;
    plan?: string;
    endsAt?: string;
    problem?: 'revoked' | 'ended' | 'model';
}

/**
 * Лимит провайдера, пока он держится (docs/plans/provider-limits.md): почему, до когда (ISO, UTC) и слова колонки —
 * «Дневной лимит DuoWave закончился. Он обновится в 7:00.». Пока он держится, вопросы идут к запасной.
 */
export interface ProviderLimit {
    reason: 'busy' | 'later' | 'day' | 'week' | 'budget' | 'absent' | 'plan' | 'service' | 'credits' | 'ended' | 'revoked';
    until?: string;
    words: string;
}

/**
 * What a counted call to DuoWave is for (docs/plans/cloud-subscription-contract.md, section 4): the conversation's
 * models, the models of works, hearing, voice, the running time of the agent's machine in the cloud.
 */
export type DuowaveUse = 'talk' | 'agent' | 'hearing' | 'voice' | 'machine';

/** A use DuoWave holds on its own: the conversation goes on while the works wait, or the other way round. */
export interface ProviderUseLimit extends ProviderLimit {
    use: DuowaveUse;
    /** The budget that refused it. */
    pocket?: string;
}

/**
 * A budget of the account at DuoWave as a share with its dates: a person sees a share, never the number. `id` is
 * `plan`, `agent`, `machine`, `topup`, or one the hub has no words for (then `title` is the cloud's name for it).
 */
export interface SubscriptionPocket {
    id: string;
    title?: string;
    covers: DuowaveUse[];
    percent: number;
    /** From 80% `near`, from 95% `last`, spent `out`. */
    level: 'fine' | 'near' | 'last' | 'out';
    /** When it is full again. */
    resetsAt?: string;
    /** When what is left of it burns (bought tokens). */
    expiresAt?: string;
    /** A day's limit inside it. */
    day?: { percent: number; resetsAt?: string };
}

/** The pages of the cabinet the account offers: opened by `api.accountLink`. */
export type AccountPage = 'plans' | 'topup' | 'manage' | 'usage';

/**
 * The account at DuoWave on its provider's card (docs/plans/cloud-subscription.md, stage 1): the plan, what it holds,
 * the budgets, where each use stands and which pages of the cabinet there are. The hub asks the cloud by itself.
 */
export interface ProviderSubscription {
    plan: { tier?: string; title?: string; state: 'none' | 'active' | 'grace' | 'ended'; renews: boolean; endsAt?: string };
    services: Array<'thinking' | 'hearing' | 'voice' | 'machine'>;
    pockets: SubscriptionPocket[];
    uses: Array<{
        use: DuowaveUse;
        /** `own`: the person's own key pays it; `waiting`: the person waits for the budget; `absent`: not in the plan. */
        state: 'fine' | 'near' | 'out' | 'own' | 'waiting' | 'absent' | 'ended';
        pocket?: string;
        until?: string;
        /** The use is held and nobody answered yet: `words` say why. */
        asks?: boolean;
        words?: string;
    }>;
    links: AccountPage[];
    /** The key of the person's own that takes the tasks over at their word («Запасная»); none — not connected. */
    own?: { provider: string; title: string; model: string };
}

/** Один счётчик DuoWave: потрачено, лимит и когда обновится (день) или кончится период (неделя). */
export interface QuotaPart {
    used: number;
    limit: number;
    resetsAt?: string;
}

/** Сколько потрачено, как сказал шлюз DuoWave (`x-quota-*`, `GET /v1/quota`). Числа — его токены: показываем процент. */
export interface ProviderQuota {
    day?: QuotaPart;
    period?: QuotaPart;
    at: string;
}

/**
 * Где вход: ждёт человека, обменивает код, выполнен (кто получил ключ; `note` — что осталось сделать, например
 * «доступа пока нет») или не вышел (почему).
 */
export type SignInStatus =
    | { state: 'waiting' }
    | { state: 'working' }
    | { state: 'done'; title: string; note?: string }
    | { state: 'failed'; message: string };

/** Последняя «Проверка» провайдера. */
export interface ProviderCheck {
    at: string;
    ok: boolean;
    model?: string;
    firstWordMs?: number;
    tools?: boolean;
    problem?: string;
}

/** Провайдер, добавленный в пульте: ключа нет ни в одном ответе — только задан ли и его хвост. */
export interface ProviderView {
    id: string;
    preset: string;
    kind: 'anthropic' | 'openai';
    title: string;
    baseUrl: string | null;
    options: Record<string, string>;
    key: { set: boolean; hint?: string };
    /** The hearing, the voice or the live talk goes by this key: it stays when the provider is removed. */
    keyStays?: boolean;
    needsKey: boolean;
    editableUrl: boolean;
    models: string[];
    /** What the hub advises of this very account: the newest of the advised lines its key has. None from an older hub. */
    suggested?: { fast: string; smart?: string };
    /** Its decision models: never offered as the fast, the smart or the backup one. */
    decisionModels?: string[];
    /** Those of them a person added by name. */
    decisionAdded?: string[];
    check: ProviderCheck | null;
    cloud: boolean;
    local: boolean;
    brand?: string;
    account?: ProviderAccount;
    /** Доступ, как его назвал сервис (DuoWave); нет — сервис о доступе ничего не говорил. */
    access?: ProviderAccess;
    /** Лимит, пока он держится. */
    limit?: ProviderLimit;
    /** Расход за день и за период (DuoWave). */
    quota?: ProviderQuota;
    /** The account at DuoWave: its plan and budgets. Absent for any other provider and for a cloud that tells none. */
    subscription?: ProviderSubscription;
    /** The uses DuoWave holds on their own now. */
    useLimits?: ProviderUseLimit[];
    /** Модель помощника: строку ведёт шлюз (адрес и ключ — в «Помощниках»); `builtin` — сервер моделей этого компьютера. */
    helper?: { id: string; name: string; kind: HelperKind; state: HelperState; builtin?: boolean };
    /** Сколько ждать первого слова модели, если в карточке не задано (`options.firstWordS`), в секундах. */
    firstWordDefaultS: number;
}

/** Where a connection card comes from (docs/plans/connections.md, §9): the build, the main feed, an extra feed, an own source. */
export type McpCardSource = 'built-in' | 'catalog' | 'extra' | 'own';

/** A card's category, in MagicPlace's order (mcp_cards.rs, `CATEGORIES`); an unknown one is `other`. */
export type McpCardCategory =
    | 'tasks'
    | 'notes'
    | 'mail'
    | 'calendar'
    | 'files'
    | 'chat'
    | 'design'
    | 'code'
    | 'sales'
    | 'meetings'
    | 'search'
    | 'home'
    | 'music'
    | 'other';

/**
 * A catalog card's own mark (decision 8): one path of SVG's path grammar, checked by the hub, never markup. `dark` and
 * `light` are `#rrggbb` where the brand's colour reads on that theme; none — the text's colour.
 */
export interface McpCardIcon {
    path: string;
    viewBox?: string;
    fillRule?: 'evenodd' | 'nonzero';
    dark?: string;
    light?: string;
    /** The library and its version: `simple-icons@16.36.0`. */
    source?: string;
}

/** How a card signs in (docs/plans/connections.md, §1 «Sign-in»): the first way that works. */
export interface McpCardSignIn {
    /** The hub registers itself at the service: a dynamic registration or DuoWave's client document. */
    self: boolean;
    /** DuoWave's app at the service, which keeps no secret: the hub signs in with it by itself. */
    ours: boolean;
    /** DuoWave's app whose secret DuoWave's sign-in exchange keeps (decision 18): off while the release has no exchange. */
    exchange: boolean;
    /** The guide for «Свой ключ»: where the person makes an app at the service, what to do there, whether it wants the secret. */
    ownKey: {
        url: string;
        steps: string[];
        secret: boolean;
        /** It asks for the app's directory too (Microsoft's tenant): optional, empty — any work or school account. */
        tenant?: boolean;
    } | null;
}

/**
 * A connection card the hub can add (docs/plans/connections.md, §1): built in, or of the catalog. A server added from
 * it keeps the card's id in `preset`; `replaces` is the old preset id of the 8 built-in ones.
 */
export interface McpPreset {
    /** `p-<12 hex>`. */
    id: string;
    version: string;
    title: string;
    description: string;
    category: McpCardCategory;
    brand?: string;
    transport: 'stdio' | 'http';
    command?: string;
    args?: string[];
    /** Its server's address; none where the card asks for the person's own (`address`). */
    url?: string;
    /** It asks for the person's own address at the service or of the server they run, before «Подключить»: sent as `url`. */
    address?: { title: string; placeholder: string; hint?: string };
    auth: 'none' | 'token' | 'oauth';
    fields: Array<{ name: string; title: string; secret: boolean; placeholder?: string; url?: string }>;
    /** Tools on at first sight: all, the read-only ones, these names. */
    enable: { all?: boolean; readOnly?: boolean; names?: string[] };
    install?: { runner: 'npx' | 'uvx'; package: string };
    outside: boolean;
    capability?: string;
    note?: string;
    order: number;
    /** It searches or reads the web: with none connected «Подключения» suggests these. */
    webSearch: boolean;
    source: McpCardSource;
    /** Signed by DuoWave: built in, or of the signed main feed. */
    signed: boolean;
    signIn: McpCardSignIn;
    /** The old preset id: `homeassistant`, `tavily`, `brave`, `exa`, `apify`, `fetch`, `todoist`, `notion`. */
    replaces?: string;
    icon?: McpCardIcon;
    /** The last hand check: its date and the gateway version. */
    checked?: { date: string; gateway: string };
    /** A server inside the hub (`microsoft365`): there is no program and no address to show. */
    builtIn?: string;
    /** Tools that run in the background as a work. */
    long?: string[];
    /** Tools whose run costs money. */
    paid?: string[];
    /** An extra feed's or an own source's: who publishes it, and the feed's address. */
    publisher?: string;
    feed?: string;
    /** Можно подключить сейчас; иначе — почему нет (нет адреса Home Assistant). */
    ready: boolean;
    why?: string;
}

/** A card for a newer DuoWave than the hub's: what it is and the version it needs, nothing of how it connects. */
export interface McpLater extends Pick<McpPreset, 'id' | 'version' | 'title' | 'description' | 'category' | 'brand' | 'icon' | 'source'> {
    needsGateway: string;
}

/** How a server signs in: as it did, or as its next sign-in will; `needs_own_key` — only with «Свой ключ». */
export type McpSignIn = 'self' | 'ours' | 'exchange' | 'own_key' | 'needs_own_key';

export type McpState = 'off' | 'connecting' | 'ready' | 'error' | 'login';

export interface McpTool {
    name: string;
    title: string;
    description: string;
    on: boolean;
    /** Сервер поменял описание после «включить»: выключен, пока не включите снова. */
    changed: boolean;
    readOnly: boolean;
    destructive: boolean;
    openWorld: boolean;
    hint?: string;
    /** «В фоне»: вызов — фоновое дело, итог скажут позже (docs/plans/long-tools.md). */
    background: boolean;
    /** «Платный»: перед запуском спрашивают «Запускать?». */
    paid: boolean;
    /** Только для окон своего сервера: модели его не предлагают (MCP Apps, `visibility`). */
    appOnly: boolean;
    /** Окно инструмента (docs/plans/mcp-apps.md), когда оно у него есть. */
    window?: McpToolWindow;
}

/**
 * Окно инструмента для владельца: его страница, адреса, которые она объявляет (известны, когда шлюз её прочёл), и
 * одобренные. Включить инструмент — одобрить то, что страница объявляет тогда.
 */
export interface McpToolWindow {
    uri: string;
    /** The tool is on, its window came later: words only until the tool is turned on again with it. */
    waits: boolean;
    /** Страницу прочли: `domains` — то, что она объявляет. */
    read: boolean;
    domains: string[];
    approved: string[];
}

export interface McpServer {
    id: string;
    /** Its card's id (`server.preset === card.id`); rows of the old presets carry it too. None — added by hand. */
    preset: string | null;
    title: string;
    brand?: string | null;
    /** Where its card comes from; `registry` — a find of the open MCP Registry, not checked by DuoWave; none — added by hand. */
    source?: McpCardSource | 'registry';
    /** Only for a server that signs in by OAuth. */
    signIn?: McpSignIn;
    /** «Свой ключ» given: its client id, and whether a secret is kept. The secret itself never comes. */
    ownKey?: { clientId: string; secret: boolean; tenant?: string };
    /** Its card as `presets` shows it (its mark, its source, the «Свой ключ» guide), also when that list no longer has it. */
    card?: McpPreset;
    transport: 'stdio' | 'http';
    command?: string;
    args?: string[];
    url?: string;
    /** The person's own address, where its card asked for one: a change goes as `url`. */
    address?: string;
    auth: 'none' | 'token' | 'oauth';
    enabled: boolean;
    note: string;
    capability: string | null;
    voice: boolean;
    adminOnly: boolean;
    outside: boolean;
    /** «Агенту можно»: agents use its tools through DuoWave. */
    agents: boolean;
    /** «Приложениям можно»: the home's apps call its tools over the bus (`call:mcp/<id>`), widgets-apps §7. */
    apps: boolean;
    /** With its windows it changes its tools: words only until «Показывать окна» (`windows: true`). */
    windowsWait?: boolean;
    cloud: boolean;
    /** It reaches the web: search or a page by its address (agent-first, stage 6). */
    search?: boolean;
    state: McpState;
    detail?: string;
    server?: { name: string; version: string };
    secrets: Array<{ kind: 'env' | 'header' | 'token'; name: string; set: boolean; hint?: string }>;
    tools: McpTool[];
    instructions: { text?: string; approved: boolean };
    install?: { runner: 'npx' | 'uvx'; package: string };
    log: string[];
}

export interface McpView {
    presets: McpPreset[];
    /** The catalog's cards for a newer DuoWave than this hub's: shown, never added. */
    later?: McpLater[];
    /** This hub's OAuth return address: «Свой ключ» asks the person to paste it into their app at the service. */
    callback: string;
    /** DuoWave's sign-in exchange is on in this release (decision 18). */
    exchange: boolean;
    servers: McpServer[];
    toolsOn: number;
    toolsLimit: number;
    /** «Окна MCP-серверов»: один переключатель на все серверы (docs/plans/mcp-apps.md, решение 3). */
    windows: boolean;
}

/**
 * Окно вызова инструмента MCP-сервера (MCP Apps, docs/plans/mcp-apps.md): с чем его открыть — сервер и инструмент,
 * вход и итог вызова, адреса страницы. Ушедшее (закрыли, прошёл час, сервер убрали) — только id и `alive: false`.
 */
export interface McpWindowView {
    id: string;
    alive: boolean;
    server?: string;
    serverId?: string;
    tool?: string;
    toolTitle?: string;
    /** Инструмент, как его перечислил сервер: для `toolInfo` окна. */
    toolInfo?: Record<string, unknown>;
    arguments?: Record<string, unknown>;
    /** Итог вызова, как он пришёл: `content`, `structuredContent`, `_meta`. */
    result?: Record<string, unknown>;
    /** Слова инструмента, как их прочла модель: видны, когда окна уже нет. */
    text?: string;
    domains?: { allowed: { connect: string[]; resource: string[]; frame: string[]; baseUri: string[] }; asked: string[] };
    prefersBorder?: boolean;
    /** Писало слишком часто и остановлено. */
    stopped?: boolean;
    /** Что оно сказало в разговор. */
    said?: string[];
    /** Где был вызов: `computer` или id колонки. */
    device?: string;
}

/** Вызов инструмента из окна: итог, как его дал сервер, или вопрос человеку сначала. */
export interface McpWindowCall {
    result?: Record<string, unknown>;
    confirm?: { tool: string; text: string; destructive: boolean; paid: boolean };
}

/**
 * Слова окна в разговор: фраза, которую пульт говорит сейчас, или вопрос человеку сначала. У дела агента — `sent`:
 * слова ушли агенту, `said` — что видит человек.
 */
export interface McpWindowMessage {
    phrase?: string;
    ask?: string;
    sent?: boolean;
    said?: string;
}

export interface McpServerInput {
    preset?: string;
    title?: string;
    transport?: 'stdio' | 'http';
    command?: string;
    args?: string[] | string;
    url?: string;
    auth?: 'none' | 'token' | 'oauth';
    /** Значения — секреты: пустая строка убирает, отсутствие — не меняет. */
    env?: Record<string, string>;
    headers?: Record<string, string>;
    token?: string;
    note?: string;
    capability?: string | null;
    voice?: boolean;
    adminOnly?: boolean;
    enabled?: boolean;
    outside?: boolean;
    agents?: boolean;
    apps?: boolean;
    /** «Показывать окна» of a server that waits for it (`windowsWait`). */
    windows?: true;
    /** «Свой ключ», only for a server that signs in by OAuth: an object sets it, null takes it away (a change only). */
    ownKey?: McpOwnKey | null;
    /** A find of the open MCP Registry (§3): its name there, with its version, `io.github.owner/server@1.0.0`. */
    registry?: string;
}

/** «Свой ключ»: the client id of the person's own app at the service, and its secret where the service wants one. */
export interface McpOwnKey {
    clientId: string;
    clientSecret?: string;
    /** The app's directory where the card asks for one (Microsoft's tenant id or domain, `consumers`). */
    tenant?: string;
}

/** A value a find asks for: a header of its address or a variable of its program. */
export interface McpFindVariable {
    name: string;
    /** None when the registry gives none. */
    description?: string;
    required: boolean;
    secret: boolean;
}

/**
 * «Найти ещё» (docs/plans/connections.md, §3): a server of the open MCP Registry as this hub can add it. Not checked by
 * DuoWave: it is added as «Свой сервер», with «Агенту можно» off. Programs come only on a computer.
 */
export interface McpFind {
    /** The registry's name: `io.github.owner/server`. */
    name: string;
    title: string;
    description: string;
    version: string;
    website?: string;
    /** Its servers by address, shown with the address in full. */
    remotes: Array<{ url: string; headers: McpFindVariable[] }>;
    /** Its programs: `npx` or `uvx`, with the package and its version. */
    programs: Array<{ command: string; args: string[]; package: string; env: McpFindVariable[] }>;
    /** A card of this hub with the same address: the find shows as the card. */
    card?: string;
}

export interface McpFindPage {
    finds: McpFind[];
    /** The registry's cursor of the next page: «Показать ещё». */
    next?: string;
}

/** Событие проверочного чата «Спросить мозг». */
export type AskEvent =
    | { type: 'start'; model: string; provider: string; tools: number }
    | { type: 'text'; text: string; ms: number }
    | { type: 'tool'; name: string; server?: string; input: Record<string, unknown> }
    /** `view` — окно вызова (docs/plans/mcp-apps.md): пульт открывает его по этому id. */
    | { type: 'result'; name: string; content: string; isError: boolean; outside: boolean; ms: number; view?: string }
    | { type: 'done'; ms: number }
    | { type: 'error'; message: string };

/** Вопрос модели из пульта: события приходят по мере ответа; abort — прервать. */
export async function askBrain(question: string, fresh: boolean, onEvent: (event: AskEvent) => void, signal?: AbortSignal): Promise<void> {
    const response = await fetch(gw('/api/v1/brain/ask'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream', ...authHeaders() },
        body: JSON.stringify({ question, fresh }),
        signal,
    });
    if (!response.ok || !response.body) throw new ApiError(response.status, await response.text().catch(() => ''));
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        for (let end = buffer.indexOf('\n\n'); end >= 0; end = buffer.indexOf('\n\n')) {
            const chunk = buffer.slice(0, end);
            buffer = buffer.slice(end + 2);
            const data = chunk
                .split('\n')
                .filter((line) => line.startsWith('data: '))
                .map((line) => line.slice(6))
                .join('\n');
            if (data) onEvent(JSON.parse(data) as AskEvent);
        }
    }
}

/** Событие чата с агентом мастерской: его слова, инструменты, которые он зовёт, и что они вернули. */
export type WorkshopEvent =
    | { type: 'start'; model: string; provider: string }
    | { type: 'text'; text: string; ms: number }
    | { type: 'tool'; name: string; input: Record<string, unknown> }
    | { type: 'result'; name: string; content: string; isError: boolean; ms: number }
    | { type: 'done'; ms: number }
    | { type: 'error'; message: string };

/** Читает поток событий (server-sent events) ответа шлюза. */
async function readEvents<T>(response: Response, onEvent: (event: T) => void): Promise<void> {
    if (!response.ok || !response.body) throw new ApiError(response.status, await response.text().catch(() => ''));
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        for (let end = buffer.indexOf('\n\n'); end >= 0; end = buffer.indexOf('\n\n')) {
            const chunk = buffer.slice(0, end);
            buffer = buffer.slice(end + 2);
            const data = chunk
                .split('\n')
                .filter((line) => line.startsWith('data: '))
                .map((line) => line.slice(6))
                .join('\n');
            if (data) onEvent(JSON.parse(data) as T);
        }
    }
}

/** Сообщение агенту мастерской о черновике: события приходят по мере ответа; abort — прервать. */
export async function workshopChat(draft: string, message: string, fresh: boolean, onEvent: (event: WorkshopEvent) => void, signal?: AbortSignal): Promise<void> {
    const response = await fetch(gw(`/api/v1/workshop/drafts/${encodeURIComponent(draft)}/chat`), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream', ...authHeaders() },
        body: JSON.stringify({ message, fresh }),
        signal,
    });
    await readEvents(response, onEvent);
}

/**
 * What dictation shows (`GET /api/v1/dictation/events`, server-sent events), until the stream ends or `signal` aborts.
 * An EventSource cannot send the sign-in header, so the stream is read by fetch, like the answers above; it always goes
 * to this computer's own gateway, past the pass. `opened`: the gateway took the stream (its first line is a comment).
 */
export async function dictationEvents(onEvent: (event: DictationEvent) => void, signal: AbortSignal, opened?: () => void): Promise<void> {
    const response = await fetch('/api/v1/dictation/events', {
        headers: { Accept: 'text/event-stream', ...authHeaders() },
        signal,
        cache: 'no-store',
    });
    if (response.ok) opened?.();
    await readEvents(response, onEvent);
}

/** What call notes show (`GET /api/v1/meetings/events`), read as dictation's are: this computer's own gateway. */
export async function meetingEvents(onEvent: (event: MeetingEvent) => void, signal: AbortSignal, opened?: () => void): Promise<void> {
    const response = await fetch('/api/v1/meetings/events', {
        headers: { Accept: 'text/event-stream', ...authHeaders() },
        signal,
        cache: 'no-store',
    });
    if (response.ok) opened?.();
    await readEvents(response, onEvent);
}

export type OnLimit = 'ask' | 'alice' | 'say';

export interface BrainPick {
    provider: string;
    model: string;
}

/** «Мозг» в пульте: провайдеры, выбор моделей и модель из .env, которая отвечает, пока выбора нет. */
export interface BrainView {
    presets: ProviderPreset[];
    providers: ProviderView[];
    /**
     * `backup` — запасная: отвечает, когда выбранная модель не ответила; провайдер `env` — модель из .env. `backupBy` —
     * запасную выбрал шлюз сам (`gateway`) или человек от неё отказался (`declined`); нет при запасной — выбрал человек,
     * нет без запасной — «пусть выберет шлюз». `autoBackup` — шлюз ставит запасную сам, пока от неё не отказались, и
     * понимает `backup: 'auto'` (решение 18 плана docs/plans/home-and-helpers.md); у шлюза без блока (0.13.0, 0.14.0)
     * его нет.
     */
    choice: {
        fast: BrainPick | null;
        smart: BrainPick | null;
        effort: LlmEffort;
        backup?: BrainPick | null;
        backupBy?: 'gateway' | 'declined';
        autoBackup?: boolean;
        /** «Когда кончился лимит, а запасной нет» (в «Вместе»): спросить голосом, отдавать Алисе, сказать, когда обновится. */
        onLimit?: OnLimit;
        /**
         * «Выбирать самому» (docs/plans/one-interface.md, stage 10): the gateway keeps the fast or the smart model
         * itself, and `fast` / `smart` say what it took (null: nothing to take, the .env model answers). A gateway
         * before it sends neither field.
         */
        autoFast?: boolean;
        autoSmart?: boolean;
    };
    status: BrainStatus;
    env: { provider: BrainStatus['provider']; title: string; models: { fast: string; smart: string }; usable: boolean; cloud: boolean };
    /** Строка шлюза о запасной: выбрал сам (и что это может стоить денег), нужна, закрыта регулятором. */
    note?: { kind: 'backupAuto' | 'backupNeeded' | 'backupClosed'; text: string };
    /** Код приглашения DuoWave ждёт следующего входа: показать «Получить подарок». Сам код шлюз не отдаёт. */
    invite?: boolean;
    /** DuoWave's subscription is turned on in this home (a developer's hidden option); off, nothing of it is shown. */
    subscriptionOn?: boolean;
}

export interface ProviderInput {
    preset?: string;
    title?: string;
    baseUrl?: string;
    /** Не передан — ключ прежний; пустая строка — убрать. */
    key?: string;
    options?: Record<string, string>;
}

/**
 * Что это за сборка шлюза (только у шлюза на Rust): версия, сборка ли для самой колонки и что в ней есть. Что где
 * доступно сейчас — не отсюда, а из списка шлюза (availability.ts).
 */
export interface BuildInfo {
    version: string;
    station: boolean;
    /** models, voiceLab, calls, stationConnect, mcpPrograms */
    features: string[];
    /** Режимы, которые можно включить сейчас. Шлюз постарше не присылает — тогда все три. */
    modes?: PanelMode[];
    /** Версия API пары «компьютер — колонка». */
    peerApi?: number;
}

/** Состояние шлюза из его базы: кто выбрал режим, страховка, где главные настройки. */
export interface GatewayState {
    modeBy: 'person' | 'auto';
    auto?: { from: PanelMode; to: PanelMode; reason: string; at: string };
    safety: boolean;
    safetyLast?: { what: string; at: string };
    settingsHome: 'station' | 'pc';
}

/** Что компьютер знает о шлюзе на колонке. */
export interface StationPlacementRecord {
    placement: Placement;
    address: string;
    port: number;
    device?: string;
    settingsHome: 'station' | 'pc';
    autoUpdate: boolean;
    managed: boolean;
    homeKeyId?: string;
    movedAt?: string;
}

/** Голос колонки, пока компьютер даёт ей свой (`/api/v1/models/home-voice`). */
/** Модель голоса персонажа на компьютере-Турбо (п. 40; договор — side-session-notes/…/voice-plan-contract.md). */
export interface VoicePlanEngine {
    id: CloneEngineId;
    title: string;
    /** Как голос встанет под неё: готовый снимок из пакета, отпечаток с образца, никак. */
    way: 'snapshot' | 'reference' | 'none';
    supported: boolean;
    reason?: string | null;
    state: 'ready' | 'installing' | 'missing' | 'unsupported';
    percent?: number | null;
    doneMb?: number | null;
    totalMb?: number | null;
    diskMb: number;
    freeDiskMb?: number | null;
    diskFits?: boolean;
    ramMb: number;
    freeRamMb?: number | null;
    ramFits?: boolean;
    device?: 'mps' | 'cuda' | 'cpu';
    recommended?: boolean;
    /** Ближе всех к голосу, но медленнее советуемой. */
    bestQuality?: boolean;
}

/** План голоса персонажа от Турбо: модели, выбранная, запасной голос, ход. */
export interface VoicePlan {
    engines: VoicePlanEngine[];
    /** Модель, с которой голос идёт: та, что ставится для ждущего голоса этого персонажа, иначе `wanted`. */
    chosen?: string | null;
    /** Модель по желанию: слово центра, названная им раньше или выбор самого Турбо (шлюз постарше не присылает). */
    wanted?: string | null;
    fallback?: { cardId: string; title: string; installed: boolean; sizeMb?: number | null } | null;
    progress?: {
        stage: 'model' | 'voice';
        engine: string;
        percent?: number | null;
        doneMb?: number | null;
        totalMb?: number | null;
        /** Словами: мегабайты и скорость скачивания, «скачивание стояло — повторяю» (п. 66). */
        detail?: string | null;
    } | null;
    voiceOn: boolean;
    computer?: string | null;
    /** Модель для этого плана не встала — словами («Hugging Face не отвечает — …»), п. 66–67. */
    failed?: string | null;
}

/**
 * Голос, который ждёт, глазами дома (`GET /api/v1/home/voice/pending`, проверка начисто 19.11): ждущий голос центра
 * или Турбо, что даёт голос, — с именем и персонажем, за которого он говорит. `turbo: null` — голос ждёт на самом центре
 * (компьютер — центр) или компьютера с голосом нет; `pending: null` — ничего не ждёт (или Турбо не на связи).
 */
export interface HomeVoiceWaiting {
    turbo: { id: string; name: string; up: boolean } | null;
    /**
     * `backupOf` — голос запасной: персонаж, которому он нужен, и почему свой голос персонажа тут не запустится
     * (`why` — слова шлюза: «На Windows нужна видеокарта NVIDIA.»); шлюз постарше его не присылает.
     */
    pending:
        | (TtsPending & {
              title: string;
              character?: string | null;
              package?: string | null;
              backupOf?: { title: string; why?: string | null } | null;
          })
        | null;
}

/** Ответ владельца ждущему голосу: включить при ОЗУ впритык, повторить не вышедшее, забыть. */
export type HomeVoiceAnswer = 'anyway' | 'retry' | 'cancel';

/** Голос персонажа глазами центра: Турбо, его план (null — не на связи, нет или старый), выбор центра. */
export interface HomeVoicePlan {
    turbo: { id: string; name: string; up: boolean } | null;
    plan: VoicePlan | null;
    /** Модель, названная хозяином, или WITHOUT_VOICE: персонажа выбрали без его голоса. */
    chosen: string | null;
}

/** Вместо модели голоса персонажа: свой голос ему не нужен, компьютер ничего не скачивает (home/character.rs). */
export const WITHOUT_VOICE = 'none';

export interface HomeVoice {
    /** Компьютер помогает колонке, и голос он даёт («Этот компьютер» → «Даю»). */
    offered: boolean;
    /** Компьютер даёт голос сейчас. */
    up: boolean;
    /** Компьютер на связи, даже если его голос ещё не готов (шлюз постарше не присылает — тогда как `up`). */
    reached?: boolean;
    /** Имя голоса компьютера («Baya»); нет — компьютер не на связи или у голоса только id. */
    voice?: string;
    /** Облачный голос колонки настроен (`/api/v1/speech/cloud`): без компьютера говорит он. */
    cloud?: boolean;
    /** У хаба есть свой голосовой сервер: свой голос персонажа зазвучит и без помощника. Хаб постарше не говорит. */
    own?: boolean;
    chosen: 'computer' | 'cloud' | 'alice';
    /** Как говорит голос компьютера: own — и ответы Яндекса им, mixed — только наши. */
    provider: 'own' | 'mixed' | 'yandex' | 'none';
}

/** Разрешение системы для приложения DuoWave на этом компьютере (docs/plans/permissions.md). */
export type PermissionItem = 'localNetwork' | 'microphone' | 'firewall' | 'networkProfile' | 'notifications' | 'accessibility' | 'screenRecording';
/** `notAsked` — система ещё не спрашивала; `unknown` — не прочитать, считается разрешённым. */
export type PermissionState = 'granted' | 'denied' | 'notAsked' | 'unknown';
/** Что делает кнопка строки: вопрос системы (macOS), её настройки, разрешение брандмауэра (одно окно UAC). */
export type PermissionAction = 'ask' | 'open' | 'allowFirewall';

export interface PermissionRow {
    item: PermissionItem;
    state: PermissionState;
    action?: PermissionAction;
    /** Сети, о которых строка «Общедоступная сеть». */
    networks?: string[];
}

/** `GET /api/v1/permissions`: разрешения этого компьютера. Без приложения DuoWave (сервер, колонка) — пусто. */
export interface PermissionsView {
    os: 'mac' | 'windows' | 'linux';
    /** Шлюз запущен приложением DuoWave на компьютере. */
    app: boolean;
    /** Пульт открыт на самом этом компьютере: только тогда кнопки что-то открывают. */
    here: boolean;
    items: PermissionRow[];
}

/** `GET /api/v1/system/windows-network`: на Windows — что закрывает компьютер для колонки; иначе `windows: false`. */
export interface WindowsNetworkView {
    windows: boolean;
    network?: {
        networks: Array<{ alias: string; category: string }>;
        firewall: Array<{ name: string; enabled: boolean }>;
        rules: Array<{ name: string; action: string; profile: string }>;
    };
    likelyClosed: boolean;
    advice?: string;
}

// ─── Dictation (docs/plans/dictation.md; crates/duowave-pc/src/dictation/routes.rs) ─────────────────────────────────

/**
 * What hears a dictation: as talk hears (`talk`, the default since 19.12), this computer, or the cloud set up for hearing
 * (never the cloud unless chosen, here or for talk). Call notes keep `home` or `cloud`.
 */
export type DictationHearing = 'talk' | 'home' | 'cloud';

/**
 * This computer's dictation settings (`dictation`): `PUT /api/v1/dictation` takes them whole. `key` is a combination
 * (`Alt+Shift+Space`; modifiers `Control`, `Alt`, `Shift`, `Super`) or a modifier alone (`AltRight`, `MetaRight`,
 * `ControlRight`, `Fn`). `language` null: the home's; `microphone` null: «Автоматически».
 */
export interface DictationSettings {
    on: boolean;
    key: string;
    /** The sounds at the start and the end (Handy's marimba). Off unless chosen. */
    sounds: boolean;
    /** Percent. */
    soundVolume: number;
    /** The speakers or headphones by id; none: the system's choice. */
    soundOutput: string | null;
    /** The computer's own sound muted while dictating. */
    muteWhileDictating: boolean;
    language: string | null;
    hearing: DictationHearing;
    microphone: string | null;
    /** Typed letter by letter instead of pasted. */
    typing: boolean;
    /** Spoken commands («новая строка», «точка» said alone) act instead of being written. */
    commands: boolean;
    /** The pill on screen while dictating. */
    pill: boolean;
}

/** Whether a choice can hear now, with what, or why not. */
export interface DictationHearingState {
    ready: boolean;
    model?: string;
    /** `cloudClosed`: DuoWave's hearing is chosen and does not serve now (its budget is spent, its plan is over). */
    why?: 'noHome' | 'notReady' | 'noCloud' | 'cloudClosed';
    /** Why the cloud does not hear, in the gateway's words, when it has them. */
    problem?: string;
}

/** Speakers or headphones the sounds may play on. */
export interface DictationOutput {
    id: string;
    name: string;
    default: boolean;
}

export interface DictationMicrophone {
    id: string;
    name: string;
    builtIn: boolean;
    bluetooth: boolean;
    default: boolean;
}

/**
 * `GET /api/v1/dictation`: only a caller on this computer with the settings right. `app` false: the desktop app gave no
 * hands (a server, Docker, the speaker), and there is no dictation here.
 */
export interface DictationView {
    app: boolean;
    os: 'mac' | 'windows' | 'linux';
    settings: DictationSettings;
    /** The key as the app watches it now; none while it is not watched. */
    keyKind?: 'modifier' | 'combination';
    /** Why the key is not watched: another program holds it, no Accessibility. */
    keyProblem?: string;
    /** Accessibility on a Mac (always true elsewhere): without it the text only goes to the clipboard. */
    trusted: boolean;
    dictating: boolean;
    home: DictationHearingState;
    cloud: DictationHearingState;
    /** What «Как в разговоре» hears with now. Missing from a gateway older than that choice. */
    talk?: 'home' | 'cloud';
    microphones: DictationMicrophone[];
    /** Missing from a gateway older than the sound choice. */
    outputs?: DictationOutput[];
    /** Dictations that were not recognised: their sounds wait here a day, the last first. Missing from an older gateway. */
    kept?: DictationKept[];
}

/** A dictation that was not recognised, its sound on this computer's disk. */
export interface DictationKept {
    id: string;
    at: string;
    seconds: number;
    /** It is being recognised again now. */
    busy: boolean;
}

/** How a dictation ended: where the text went, or why nothing went in. */
export type DictationEnding =
    | 'inserted'
    | 'inserted_kept'
    | 'copied'
    | 'password_field'
    | 'field_changed'
    | 'no_permission'
    | 'elevated'
    | 'paste_by_hand'
    | 'failed'
    | 'nothing_heard'
    | 'cancelled'
    | 'no_home'
    | 'not_ready'
    | 'no_cloud'
    | 'cloud_closed'
    | 'no_microphone'
    | 'recognition_failed'
    /** Not recognised, and its sound is kept: `kept` of the `done` event names it. */
    | 'kept';

/** The last dictation, in the gateway's memory until the app restarts. */
export interface DictationLast {
    text: string;
    at: string;
    ending: DictationEnding;
    seconds: number;
    words: number;
    language?: string;
}

/** What the pill hears (`GET /api/v1/dictation/events`, this computer only). `level` is dBFS, about 20 a second. */
export type DictationEvent =
    /** The microphone is being opened and gives no sound yet; `listening` comes with its first real sound. */
    | { type: 'opening'; handsFree: boolean; trying: boolean; microphone: string; fellBack: boolean }
    /** The dictations before the one shown: how many are still being recognised, and how one has just ended. */
    | { type: 'queue'; left: number; ending?: DictationEnding }
    | { type: 'listening'; handsFree: boolean; trying: boolean; microphone: string; fellBack: boolean }
    | { type: 'level'; level: number }
    | { type: 'text'; text: string }
    | { type: 'soon'; left: number }
    | { type: 'finishing' }
    | { type: 'done'; ending: DictationEnding; words: number; seconds: number; kept?: string }
    | {
          type: 'tried';
          text: string;
          seconds: number;
          words: number;
          perMinute: number;
          recognizedMs: number;
          atHome: boolean;
          model: string;
      };

// ─── Call notes (docs/plans/hearing-core-and-apps.md, stage 3; crates/duowave-pc/src/meetings/routes.rs) ───────────

/**
 * This computer's call notes settings (`meetings`): `PUT /api/v1/meetings` takes them whole. `systemSound`: what the
 * computer plays is recorded too (the others in a call); `microphone` null: «Автоматически»; `language` null: the
 * home's; `template`: the notes' kind; `notesAtEnd`: the notes are written as soon as a meeting stops.
 */
export interface MeetingsSettings {
    systemSound: boolean;
    microphone: string | null;
    /** Call notes choose for themselves: no «Как в разговоре». */
    hearing: Exclude<DictationHearing, 'talk'>;
    language: string | null;
    template: string;
    notesAtEnd: boolean;
    /** The feature's switch (docs/plans/simpler-hub.md, H8): off records nothing and keeps the notes made. An older
     * gateway has none: on. */
    on?: boolean;
}

/** A line of a meeting's transcript: «Вы» (`you`, the microphone) or «Собеседники» (`others`, what the computer plays). */
export interface MeetingLine {
    id: number;
    who: 'you' | 'others';
    startMs: number;
    endMs: number;
    text: string;
}

/** The meeting being recorded now. */
export interface MeetingRecorder {
    id: string;
    startedMs: number;
    microphone: string;
    fellBack: boolean;
    systemSound: boolean;
    /** Why what the computer plays is not recorded, when it was asked for. */
    withoutSystemSound?: string;
    lines: MeetingLine[];
}

/** A meeting in the list. `state`: `recording`, `finished`, or `cut` (a stop cut it short; what was saved is kept). */
export interface MeetingListed {
    id: string;
    started: string;
    ended?: string;
    lengthMs: number;
    language?: string;
    state: 'recording' | 'finished' | 'cut';
    /** The notes' title. */
    title?: string;
    /** The notes' kind, when there are notes. */
    notes?: string;
    /** The notes are being written now. */
    writing: boolean;
}

/** A meeting whole: the transcript and the notes in Markdown. */
export interface MeetingWhole extends MeetingListed {
    lines: MeetingLine[];
    text?: string;
}

/**
 * `GET /api/v1/meetings`: only a caller on this computer with the settings right. `app` false: the desktop app gave no
 * ears (a server, Docker, the speaker), and there are no meetings here. `writer`: the model that writes the notes
 * («Мозг», the smart one); none when it is not set up.
 */
export interface MeetingsView {
    app: boolean;
    os: 'mac' | 'windows' | 'linux';
    settings: MeetingsSettings;
    systemSound: { supported: boolean; why?: string };
    home: DictationHearingState;
    cloud: DictationHearingState;
    microphones: DictationMicrophone[];
    recording?: MeetingRecorder;
    writer?: { model?: string; inCloud: boolean };
    templates: string[];
    meetings: MeetingListed[];
}

/** What the page hears while a meeting goes and its notes are written (`GET /api/v1/meetings/events`). */
export type MeetingEvent =
    | { type: 'started'; id: string; startedMs: number; microphone: string; fellBack: boolean; systemSound: boolean }
    | { type: 'line'; line: MeetingLine }
    | { type: 'echo'; id: number; kept: MeetingLine | null }
    | { type: 'missed'; who: 'you' | 'others'; startMs: number; endMs: number }
    | { type: 'saved'; lengthMs: number }
    | { type: 'savingFailed'; error: string }
    | { type: 'trackFailed'; who: 'you' | 'others'; error: string }
    | { type: 'finishing'; pieces: number }
    | { type: 'stopped'; id: string; lengthMs: number; lines: number }
    | { type: 'failed'; error: string }
    | { type: 'notes'; id: string; state: 'writing' | 'done' | 'failed'; error: string | null };

// ─── «Управление экраном» (docs/plans/touch.md; crates/duowave-pc/src/touch/routes.rs) ─────────────────────────────────────────

/** Whether this computer takes «Управление экраном» (docs/plans/touch-windows-linux.md): it does, only just («Включить
 * всё равно» is the person's), or it does not. */
export type TouchFit = 'fits' | 'tight' | 'no';

/** What it lacks, or has only just enough of when `tight`: a Mac's processor and macOS, a card for the model, memory, a
 * Linux new enough for Wayland. */
export type TouchLack = 'appleSilicon' | 'macOs' | 'card' | 'oldCard' | 'cardMemory' | 'driver' | 'memory' | 'oldLinux';

export interface TouchMachine {
    /** «Apple M4 Max», «AMD Ryzen 7 7800X3D». */
    chip?: string;
    /** The NVIDIA card the model runs on, or the best one that does not fit; a Mac has none here. */
    card?: { name: string; memoryGb?: number };
    memoryGb?: number;
    fit: TouchFit;
    lack?: TouchLack;
}

/** `PUT /api/v1/touch` takes any part of it. `key` is a combination as the app names it (`Ctrl+Alt+Space`). */
export interface TouchSettings {
    /** The developer's switch (stage 1): the page, the key and the works exist only with it on. */
    on: boolean;
    key: string;
    /** «ОЗУ впритык»: on all the same. */
    tightOk: boolean;
    /** «Кто может вызывать голосом» → «Вы и колонки дома»: «На компьютере …» said to a station commands this screen. */
    stations: boolean;
    /** «Телефоны» (docs/plans/phone-ear.md, decision 4): a phrase said into a phone of the home commands this screen. A
     * gateway before it has none: off. */
    phones?: boolean;
    /** «Модель засыпает»: after this many quiet minutes the server ends and gives its memory back; 0 — never. */
    sleepMinutes: number;
    /** «Слушать дальше после команды» (docs/plans/continuous-talk.md, А2): a command by voice keeps listening. A gateway
     * before it has none: on. */
    listenOn?: boolean;
    /** «Отвечать голосом» (А5): the screen says its lines; off, they are shown. A gateway before it has none: on. */
    aloud?: boolean;
}

/** Where the model and its environments are. `ready`: downloaded, the server asleep until a command. */
export type TouchPhase = 'off' | 'missing' | 'installing' | 'ready' | 'starting' | 'running' | 'failed';

/** The download's step now. */
export type TouchStep =
    | { step: 'checking' }
    | { step: 'environment'; server: boolean }
    | { step: 'model'; bytes: number; total: number }
    | { step: 'verifying' }
    /** The model answers once on the card. */
    | { step: 'trying' };

/**
 * `GET /api/v1/touch`: only a caller on this computer with the settings right. `app` false: the desktop app gave no
 * hands, and there is no «Управление экраном» here.
 */
export interface TouchView {
    app: boolean;
    os: 'mac' | 'windows' | 'linux';
    settings: TouchSettings;
    machine: TouchMachine;
    phase: TouchPhase;
    step?: TouchStep;
    error?: string;
    /** The server fell three times in five minutes: it waits for «Повторить». */
    paused: boolean;
    /** The model that finds the place a press goes to: «Dexter-1». A gateway before it names none. */
    modelName?: string;
    /** How the graphics card answered at the end of the install; `slow` — some presses will miss. None on a Mac. */
    trial?: { ms: number; slow: boolean };
    /** Bytes: `model` and `environments` on the disk once all is here, `toCome` still to come down. */
    sizes: { model: number; environments: number; toCome: number };
    permissions: { accessibility: boolean; screenRecording: boolean };
    /** The model that plans the steps: it must see pictures; `cloud` — the frames leave this computer. */
    thinking?: { title: string; cloud: boolean; pictures: boolean; recipient: string };
    /** Linux with Wayland: the system itself asks about the screen at the first command, and no program has a key of its
     * own in the others, neither ScreenWave's nor Escape. */
    wayland?: boolean;
    keyProblem?: 'taken' | 'unreadable';
    /** The work that acts now. */
    acting?: { target: string; line?: string; steps: number; trail: string[] };
    /** An older Dexter's install is on disk: «Скачать» reads «Обновить», the model stays. */
    outdated: boolean;
    /** A command could act now: «Управлять голосом» and the pill's «Экран» begin a session. */
    ready: boolean;
    /** ScreenWave's first steps in order (docs/plans/screenwave-look.md, decision 5): five on a Mac, three elsewhere, one
     * on Linux with Wayland. */
    setup?: TouchSetupStep[];
    /** The window's try: an instant command in the page's language, run with no model. */
    tryCommand?: string;
}

/** A step of ScreenWave's first enabling; `try` is never done by the gateway, the window marks it. */
export interface TouchSetupStep {
    id: 'model' | 'screen' | 'access' | 'key' | 'try';
    done: boolean;
}

/** One app's rule in «Что можно на экране». */
export interface TouchAppRule {
    bundle: string;
    name: string;
    right: AgentRight;
}

/** The person's notes for an app (`GET|PUT /api/v1/touch/notes`, docs/plans/touch-ux.md, item 10): the planner reads them while it works in that app. */
export interface TouchAppNotes {
    bundle: string;
    name: string;
    notes: string[];
}

export interface TouchNotes {
    apps: TouchAppNotes[];
    /** The apps a work was in, newest first: «Добавить приложение» offers them. The gateway keeps it; a `PUT` need not send it. */
    seen?: { bundle: string; name: string }[];
}

/** «Что можно на экране» (`GET|PUT /api/v1/touch/rights`); `PUT` takes any part, `apps` whole. */
export interface TouchRights {
    act: AgentRight;
    open: AgentRight;
    /** Sending, paying, publishing, deleting: `ask` or `never` («allow» reads as «ask»). */
    dangerous: AgentRight;
    online: AgentRight;
    apps: TouchAppRule[];
    steps: number;
    minutes: number;
}

/** The rights, and the apps never touched whatever is stored (DuoWave, the keepers of passwords). */
export interface TouchRightsView extends TouchRights {
    never: string[];
}

/** Hearing and voice through the internet (`/api/v1/speech/cloud`, docs/plans/speaker-alone.md, docs/plans/audio-providers.md). */
export type CloudPart = 'hearing' | 'voice';

/** The same, and `live`: in a call a model of the service hears and speaks by itself, while DuoWave thinks (stage 4). */
export type CloudAsk = CloudPart | 'live';

/** Who serves a part: a service's id from `CloudSpeechView.services`, or `duowave`, `custom` (an own address), `off`. */
export type CloudService = string;

/** What a service hears or speaks with. */
export interface CloudServicePart {
    /** The first serves while nobody named one. */
    models: string[];
    /** Dollars for an hour of sound, where the service names a price for it. */
    hour?: number;
    /** It hears a phrase while it is said: the sound goes out as it comes. */
    live?: boolean;
    /** The voice that speaks while nobody chose one. */
    voice?: string;
}

/** A service a person connects with a key of their own, as the hub describes it. */
export interface CloudServiceView {
    id: string;
    title: string;
    /** Where a person gets a key. */
    keyPage: string;
    /** How its keys begin, each way of it, where that tells them from another service's. */
    keyBegins?: string[];
    keySet: boolean;
    /** The key is Thinking's too. */
    keyShared: boolean;
    /** Absent: it does not hear. */
    hearing?: CloudServicePart;
    /** Absent: it does not speak. */
    voice?: CloudServicePart;
    /** Absent: it has no model that talks. */
    live?: CloudServicePart;
    /** What to know before a key is given. */
    note?: string;
}

/** A voice as its service lists it. */
export interface NamedVoice {
    id: string;
    title: string;
}

/** A voice of DuoWave's list (docs/plans/cloud-subscription-contract.md, section 8). */
export interface CloudVoice {
    id: string;
    title: string;
    languages: string[];
    /** The plan holds it. A voice of another plan is shown and cannot be chosen. */
    included: boolean;
    /** It has a sample to hear: `api.cloudVoiceSample`. */
    sampleUrl?: string;
}

/** A part as DuoWave offers it by subscription. */
export interface DuowavePart {
    /** The plan holds it: it can be chosen with no key, address or download. */
    offered: boolean;
    /** It serves now: nothing of the budget or the plan closes it. */
    open: boolean;
    problem?: string;
}

export interface CloudPartView {
    service: CloudService;
    model?: string;
    voice?: string;
    /** The voice's name for people, where the service keeps its voices by an id. */
    voiceTitle?: string;
    /** The model named here is being turned off by its service: from which day, and what serves then. `over`: it is that day already. */
    stops?: { on: string; over: boolean; next: string };
    url?: string;
    /** Слышит (говорит) сейчас: настроено и с ключом. */
    ready: boolean;
    /** Ключ лежит в сейфе шлюза. */
    keySet: boolean;
    /** Ключ общий с «Мышлением». */
    keyShared: boolean;
    /** Задано в .env шлюза, а не в пульте. */
    fromEnv: boolean;
    /** DuoWave's part that does not serve now: why, in a person's words. */
    problem?: string;
}

export interface CloudSpeechView {
    /** Шлюз колонки: он слышит и говорит через облако; у компьютера свои модели. */
    active: boolean;
    hearing: CloudPartView;
    voice: CloudPartView;
    /** «Живой разговор». Absent: a hub before 0.47. */
    live?: CloudPartView;
    /** DuoWave by subscription (docs/plans/cloud-subscription.md, stage 2); absent while nobody signed in. */
    duowave?: { hearing: DuowavePart; voice: DuowavePart; voices: CloudVoice[]; defaultVoice?: string };
    /** Those a person connects with a key. A hub before 0.47 has none: it takes OpenAI and Groq (screens/cloud-services.ts). */
    services?: CloudServiceView[];
    /** What a panel before 0.47 reads in place of `services`. */
    defaults?: {
        openaiHearingModel: string;
        groqHearingModel: string;
        openaiVoiceModel: string;
        openaiVoice: string;
        openaiVoices: string[];
    };
}

export interface CloudSpeechChange {
    part: CloudAsk;
    service: CloudService;
    model?: string;
    voice?: string;
    url?: string;
    key?: string;
    /** The hub asks the service first and keeps nothing it refuses. A hub before 0.47 does not know it. */
    check?: boolean;
}

/**
 * Everybody who can recognize the speech, or speak, for the home, with every model or voice each of them has
 * (`/api/v1/speech/choices`, docs/plans/phone-live-voice.md, section 2). The phones' settings are made of the same list.
 */
export interface SpeechChoices {
    part: CloudPart;
    now?: { id?: string; group?: string; title: string; by?: string; problem?: string };
    /** Whoever asks may change it. */
    may: boolean;
    groups: ChoiceGroup[];
    items: ChoiceItem[];
    /** The same one hears and speaks. */
    together: boolean;
}

/** One who can do it: a computer (`self` is the hub's own), a cloud, Yandex. */
export interface ChoiceGroup {
    id: string;
    kind: 'computer' | 'cloud' | 'yandex';
    title: string;
    state: 'ready' | 'key' | 'away' | 'closed';
    why?: string;
    /** It can both hear and speak. */
    both?: boolean;
}

/** One voice, or one model that recognizes speech. */
export interface ChoiceItem {
    /** `<group>:<its id there>`, only to be sent back. */
    id: string;
    group: string;
    title: string;
    model?: string;
    about?: string;
    /** Absent: every language of the home. */
    languages?: string[];
    sex?: 'female' | 'male';
    state: 'ready' | 'download' | 'loading' | 'waits';
    mb?: number;
    percent?: number;
    /** What stopped it when it was chosen last. A press tries again. */
    why?: string;
    advised?: boolean;
    own?: 'character' | 'own';
    listen?: boolean;
    /** The words come while one speaks. */
    words?: boolean;
}

/** A press: the model or the voice, and the work with it for all devices. */
export interface SpeechPress {
    part: CloudPart;
    id: string;
    /** Whoever is chosen does the other part too. */
    both?: boolean;
    /** The person agreed to a download, and to short memory. */
    install?: boolean;
    anyway?: boolean;
}

/** Размещение колонки в /health компьютера. */
export interface PlacedStation {
    key: string;
    device?: string;
    /** Имя колонки в списке компьютера («Детская»). */
    name?: string;
    placement: Placement;
    address: string;
    port?: number;
    reachable: boolean;
    seenAt?: string;
    version?: string;
}

/** Колонка, о которой запрос (`?station=`); без неё — единственная с размещением на компьютере. */
const forStation = (path: string, station?: string) =>
    station ? `${path}?station=${encodeURIComponent(station)}` : path;

export interface StationGatewayView {
    /** Какая колонка: её устройство, или «at:<адрес>» — шлюз, связанный вручную. */
    key: string;
    record?: StationPlacementRecord;
    live: {
        reachable: boolean;
        checkedAt?: string;
        seenAt?: string;
        error?: string;
        health?: { build?: { version?: string; peerApi?: number }; station?: { connected?: boolean }; placement?: PlacementHealth };
        sentRevision?: number;
        sentAt?: string;
        syncError?: string;
        /** Колонка отвечает, но не принимает ключ пары этого компьютера (401): её переустановили или сбросили (issue #11). */
        keyRefused?: boolean;
        updating: boolean;
        /** Percent of the new version's archive that went to it. */
        sent?: number;
        updateError?: string;
        /** Колонке не хватает ОЗУ: обновление идёт с остановкой DuoWave или ждёт, пока на ней тихо. Слова шлюза. */
        updateNote?: string;
    };
    version?: string;
    compatible: boolean;
    update?: string;
    /** Что сделает «Обновить колонку» (gateway/src/placement/watch.rs, `plan_update`): отправит сборку компьютера, сначала
     *  обновит компьютер, или почему нельзя. */
    plan?: StationUpdatePlan;
    /** «Обновить компьютер и колонку»: версия, которую колонка получит, когда компьютер её запустит. */
    afterComputer?: string;
    payload: { source: 'builtIn' | 'file' | 'feed' | 'none'; version: string; note: string };
    /** Когда этот компьютер последний раз взял копию дома у центра (docs/plans/home-and-devices.md, этап 3). */
    copiedAt?: string;
    /** unreached — колонка сама говорит, что не достучалась до этого компьютера (брандмауэр Windows, сеть). */
    /** keyRefused — колонка не принимает ключ пары этого компьютера: «Связать заново». */
    warnings: Array<{ kind: 'silent' | 'keyRefused' | 'voiceAway' | 'safety' | 'unreached'; text: string }>;
    copyStale: boolean;
}

/** Что сделает «Обновить колонку»: `send` — сборка компьютера сейчас; `computerFirst` — сначала компьютер, колонка
 *  следом; `blocked` — отсюда не поставить (`why`); `stationAhead` — колонка новее компьютера. */
export type StationUpdatePlan =
    | { way: 'send'; version: string }
    | { way: 'computerFirst'; version: string }
    | { way: 'blocked'; version: string; why: string }
    | { way: 'stationAhead'; station: string; computer: string };

/** Что начала кнопка «Обновить колонку»: `send` — архив уходит на колонку; `computerFirst` — обновляется компьютер. */
export interface StationUpdateStarted {
    updating: boolean;
    way: 'send' | 'computerFirst';
    version: string;
}

/** `ear` — «Ещё колонка» (этап 5 плана home-setup-flow): DuoWave на вторую колонку сразу ухом центра. */
/** `away` — «Убрать из дома»: DuoWave off the speaker (uninstall.sh), its voice back with Yandex, the home forgets it. */
/** `forget` — «Забыть без подключения»: only the home forgets the speaker, nothing changes on it. */
export type MoveTo = 'station' | 'stationServer' | 'pc' | 'yandex' | 'ear' | 'away' | 'forget';
export type MoveStepId = 'check' | 'copy' | 'install' | 'settings' | 'point' | 'arrive' | 'stop' | 'remove' | 'forget';

export interface MoveJob {
    id: string;
    to: MoveTo;
    address: string;
    status: 'running' | 'done' | 'failed';
    steps: Array<{ id: MoveStepId; state: 'pending' | 'running' | 'done' | 'failed' | 'skipped' }>;
    error?: string;
    note?: string;
    /** Почему встал: `homeOnStation` — на колонке свой дом, перенос его не затирает без «Заменить дом на колонке». */
    code?: 'homeOnStation';
    startedAt: string;
}

/** Как центр сказал код подключения (docs/plans/home-setup-flow.md, этап 2). */
export interface JoinTold {
    /** Вслух через колонку центра (в режиме сессии). */
    spoken: boolean;
    /** Окном приложения на компьютере-центре. */
    window: boolean;
    /** Строкой в терминале сервера. */
    printed: boolean;
}

/** Компьютер попросился в дом: его запрос на центре. */
export interface PairCodeAsked {
    id: string;
    address: string;
    port: number;
    expiresAt?: string;
    tries?: number;
    told?: JoinTold;
}

/** Как идёт запрос компьютера в дом: ждёт, вошёл (колонка связана), отклонён, закрыт. */
export interface PairCodeLook {
    id: string;
    status: 'pending' | 'joined' | 'denied' | 'closed';
    triesLeft: number;
    expiresAt: string;
    told: JoinTold;
    why?: string;
    joined?: boolean;
    station?: StationGatewayView;
}

/** Запрос в дом, как его видит администратор центра: с кодом, пока он открыт. */
export interface HomeJoinRequest {
    id: string;
    kind: 'turbo' | 'ear';
    name: string;
    address?: string;
    source: string;
    code?: string;
    status: 'pending' | 'joined' | 'denied' | 'closed';
    triesLeft: number;
    expiresAt: string;
    told: JoinTold;
    why?: string;
}

/** Строка «Состояния дома» (этап 4 плана home-setup-flow): что не так и чем это починить. */
export interface HomeStatusRow {
    /** `wifi` — колонка теряла Wi-Fi за сутки: сколько раз, сколько минут и вероятная причина (без действия). */
    /** `tasks` — бюджет DuoWave держит задачи агента, и человек ещё не ответил. */
    id: 'voice' | 'brain' | 'tasks' | 'turbo' | 'characterVoice' | 'mode' | 'stations' | 'wifi';
    state: 'ok' | 'warn' | 'bad';
    text: string;
    /** `windowsVoice` — голос персонажа на Турбо не пускает защита Windows (Smart App Control): что сделать, с предупреждением. */
    action?: 'pointLocal' | 'brain' | 'turbo' | 'firewall' | 'voice' | 'mode' | 'station' | 'addStations' | 'windowsVoice';
    /** Чей это брандмауэр: id шлюза того компьютера-Турбо. Кнопка «Разрешить в брандмауэре» — только на нём. */
    turbo?: string;
}

export interface HomeStatusView {
    rows: HomeStatusRow[];
    green: boolean;
}

/** «Где работает шлюз» для обоих пультов. */
export interface PlacementView {
    role: 'pc' | 'station';
    placement: Placement;
    peerApi: number;
    state: GatewayState;
    health: PlacementHealth;
    managedBy?: string;
    station?: StationGatewayView;
    /** Компьютер: каждая колонка, у которой здесь есть размещение. */
    stations?: StationGatewayView[];
    job?: MoveJob;
    homeAddresses?: string[];
}

// ─── Помощники (docs/plans/home-and-helpers.md, блок 1) ───────────────────────────────────────────────────────────

/** Что помощник даёт: умения договора 1 и договора 3 — устройства и папки компьютера (docs/plans/turbo-devices.md). */
export type Ability = 'hearing' | 'voice' | 'model' | 'messages' | 'apps' | 'history' | 'catalog' | 'devices' | 'files' | 'works';
/** Где помощник, как это говорит человек: дома, мой сервер, облако. */
export type HelperKind = 'home' | 'own' | 'cloud';
/** off — выключен в списке; self — это сам этот шлюз; twin — тот же помощник, что выше в списке. */
export type HelperState = 'unknown' | 'up' | 'down' | 'off' | 'self' | 'twin';
/** Регулятор «Что может уходить из дома»: «Только дома» · «Дом и моё облако» · «Любые облака». */
export type Away = 'home' | 'mine' | 'any';
/** Как далеко дорога: дома, моё облако, чужие облака по ключам. */
export type Reach = 'home' | 'mine' | 'foreign';

/** Где хаб (self-host 2.4): дома, на своём сервере, в облаке DuoWave. */
export type HubPlace = 'home' | 'own' | 'cloud';
/** Ход переезда хаба (self-host 2.3). */
export type HubMoveStage = 'asking' | 'packing' | 'sending' | 'committing' | 'committed' | 'failed' | 'aborted';

export interface HubMoveView {
    id: string;
    /** Запись Турбо в списке и его имя. */
    helper: string;
    name: string;
    stage: HubMoveStage;
    sent: number;
    count: number;
    bytes: number;
    epoch: number;
    why?: string;
    started: string;
}

/** GET /api/v1/home/hub: где хаб, что говорит регулятор, переезд и Турбо, куда хаб может переехать. */
export interface HubView {
    place: HubPlace;
    placeWords: string;
    placeFromEnv: boolean;
    away: Away;
    /** Регулятор пускает хаб туда, где он сейчас. */
    lets: boolean;
    epoch: number;
    canMove: boolean;
    move: HubMoveView | null;
    candidates: string[];
    moved: { to: string; to_name: string; urls: string[]; epoch: number; at: string } | null;
    paused: boolean;
    /** «Остаться хабом здесь»: a quarter of an hour after the commit the new hub has not taken the home. */
    canStay?: boolean;
    /**
     * The stations whose voice comes to this computer: they stay with it after a move. `alice` — its voice goes to
     * Yandex now, so afterwards it answers as the usual Alice; the others («Ваш ИИ») go silent.
     */
    stations?: { name: string; alice: boolean }[];
    /** The station whose gateway is the home's hub while this computer is its Турбо: the hub does not move from here. */
    hubOnStation?: string | null;
    /** Turbos joined to this hub with «Помогать хабу» off: the hub moves to one once it is on there. */
    helpOff?: string[];
    /** Turbos that only help this home and keep one of their own: the hub never moves there (their window says so). */
    otherHome?: string[];
    /** The copies moves of the hub left on this device: how many, their bytes, their size in words. */
    kept?: { count: number; bytes: number; size: string };
}

export interface AbilityView {
    id: Ability;
    ready: boolean;
    /**
     * `title`: the model as people know it, `name`: the voice's own name where the model has several (contract 5,
     * docs/plans/hub-and-devices.md); an older helper names only its file.
     */
    details?: { languages?: string[]; model?: string; voice?: string; title?: string; name?: string };
}

/** Связь, которую шлюз открыл к помощнику (этап 7): `pin` — `sha256:<hex>` или `public:<имя>`. */
export interface LinkView {
    state: 'connecting' | 'up' | 'down';
    since?: string;
    reason?: string;
    pin: string;
}

/** Помощник в списке: `builtin` — встроенный помощник этого компьютера (без адреса, без проверки по сети). */
export interface HelperView {
    id: string;
    name: string;
    kind: HelperKind;
    builtin?: boolean;
    url?: string;
    enabled: boolean;
    without: Ability[];
    key?: { set: boolean; hint?: string };
    state: HelperState;
    since?: string;
    error?: string;
    /** Регулятор его пускает. */
    allowed: boolean;
    /** Версия договора: 0 — помощник 0.11; нет — ещё не прочитан. */
    contract?: number;
    helper?: { id: string; name: string };
    version?: string;
    /** Объявленные умения, как прочитаны последний раз. */
    abilities: AbilityView[];
    link?: LinkView;
    /** Устройство звонит хабу через пересылку (docs/plans/self-host-stage3.md, 2.7): без адреса, подключается заново новым ключом. */
    /** Как устройство сопряглось снаружи. `person`: id человека, от чьего имени оно работает (телефон). */
    dial?: { ownHome: boolean; device: 'mac' | 'phone' | 'other' | string; since: string; person?: string };
    /** Пересылка дома для «Внешнего пульта»: своё окно, хаб на неё не переезжает. */
    relay?: boolean;
}

/** Строка «Где сейчас»: кто даёт умение сейчас и, если не первый по порядку, почему. */
export interface WhereRow {
    ability: Ability;
    by: 'helper' | 'here' | 'cloud' | 'yandex' | 'none';
    helper?: string;
    name?: string;
    reach?: Reach;
    first: boolean;
    why?: string;
}

/** The abilities a device may be chosen for («Где работает», docs/plans/one-interface.md, stage 10). */
export type ChosenAbility = 'hearing' | 'voice' | 'model';

/** `GET /api/v1/helpers` и ответ на каждую перемену списка. */
export interface HelpersView {
    helpers: HelperView[];
    now: WhereRow[];
    away: Away;
    gateway?: { id: string; name: string };
    /**
     * «Где работает» (stage 10): the device chosen for an ability — an entry's id, or `self` for this computer. The home
     * takes it while it gives the ability (then its `now` row names it first), the list's order otherwise. A gateway
     * before it sends nothing.
     */
    chosen?: Partial<Record<ChosenAbility, string>>;
    /**
     * The hub's own contract (crates/duowave-base/src/core/helpers/contract.rs): from 5 on it leads the computers of the home
     * (`…/helpers/{id}/computer`) and takes a cloud and Yandex as a choice of `chosen` too. A hub before it says nothing.
     */
    contract?: number;
}

/** A model or a voice chosen for a computer that was away: kept at the hub, given once the computer is back. */
export interface WaitingChoice {
    /** The card's id, and one voice of a card with several. */
    model: string;
    voice?: string;
    /** For people: the model's name, or the voice's own. */
    title: string;
    at: string;
    /** Who chose it. */
    by?: string;
    /** The work goes to this computer too, once it takes the choice. */
    take?: boolean;
    /** The computer refused it, in its own words: it is not given again by itself. */
    why?: string;
}

/** What waits for a computer of the home at the hub. */
export interface ComputerWaits {
    hearing?: WaitingChoice;
    voice?: WaitingChoice;
    /** `given`: the computer took the update and is putting `to` in. */
    update?: { all: boolean; at: string; by?: string; given?: string; to?: string };
}

/**
 * How a computer can be led from its hub now: `up`, it answers; `away`, what is chosen waits for it; `older`, its DuoWave
 * is changed only on itself; `off`, the home does not use it; `refused`, it does not let this hub lead it (`why`).
 */
export type ComputerReach = 'up' | 'away' | 'older' | 'off' | 'refused';

/** The models of a computer as its hub gives them: what was kept of a sleeping one has no downloads and no waiting voice. */
export type FarModels = Pick<ModelsView, 'asr' | 'tts' | 'ttsActive'> & Partial<ModelsView>;

/** `GET /api/v1/helpers/{id}/computer` (docs/plans/hub-and-devices.md, stage 4). */
export interface ComputerView {
    state: ComputerReach;
    why?: string;
    /** What it says now, else what it said last (`at`); null, the hub has never read it. */
    computer: {
        os?: Os | null;
        version?: string;
        /** What it knows of a new version of itself; only from one on the line. */
        update?: UpdateStatus;
        hearing?: 'here' | 'cloud';
        voice?: 'here' | 'cloud';
        models?: FarModels;
    } | null;
    at?: string;
    waits: ComputerWaits;
}

/**
 * What came of a change on a computer: it took it, or kept a later choice of its own (`why: later`), or had nothing newer
 * (`why: latest`). `pending`: the voice is on its way there. `waits`: the computer sleeps, and the hub keeps the change.
 */
export interface ComputerTook {
    taken?: boolean;
    why?: string;
    version?: string;
    pending?: TtsPending | null;
    waits?: ComputerWaits;
}

/** Помощник в /health (`placement.helpers.list`). */
export interface HelperBrief {
    id: string;
    name: string;
    kind: HelperKind;
    builtin?: boolean;
    enabled: boolean;
    state: HelperState;
    since?: string;
    abilities: Ability[];
    /** Регулятор его пускает; шлюз этапа 3 поля не присылает (пульт судит по месту, shell/role.ts). */
    allowed?: boolean;
}

/**
 * Устройство дома (docs/plans/home-and-devices.md, этап 1; gateway/src/home/devices.rs): центр, колонки, что слышат
 * для него, и Турбо. Роли — «Центр» и «Турбо»; без роли — только слышит. Слово «ухо» людям не показывается.
 */
/** `phone`: телефон, что подключился к хабу. Это пульт, не Турбо, пока сам не скажет, что даёт дому что-то своё. */
export type HomeDeviceKind = 'station' | 'computer' | 'server' | 'cloud' | 'phone';
export type HomeDeviceRole = 'centre' | 'turbo';
export type HomeDeviceState = 'online' | 'reconnecting' | 'asleep' | 'offline' | 'off' | 'unknown';

export interface HomeDevice {
    id: string;
    kind: HomeDeviceKind;
    name: string;
    roles: HomeDeviceRole[];
    /** Дом слушает через его микрофон: значок «слышит». */
    hears: boolean;
    state: HomeDeviceState;
    /** Есть копия дома: ответит сам, пока центр недоступен (этап 3). */
    copy: boolean;
    /** Центр, который ответил на этот запрос. */
    itself?: boolean;
    /** Устройство, чей это собственный запрос (телефон, Турбо по своей связи): по этой метке оно находит себя. */
    asking?: boolean;
    since?: string;
    lastSeen?: string;
    device?: string;
    model?: string;
    /** Id шлюза устройства: компьютер находит себя в списке по нему (/health `gateway.id`). */
    gatewayId?: string;
    /** The system of a computer: `mac`, `windows`, `linux`; of a phone, once its app named itself: `ios`, `android`. A
     * Турбо with an older contract than 5 does not say it. */
    os?: string;
    /** What a computer looks like, for its picture: `laptop`, `mini`, `imac`, `pc`. */
    form?: string;
    /** The device is on the line from outside the home: by the home's relay or by a private network of its owner. */
    outside?: 'relay' | 'private' | string;
    order?: number;
    enabled?: boolean;
    kept?: boolean;
    /** Турбо говорит более старым договором, чем центр: новое (установка по связи, голос персонажа) ждёт обновления. */
    older?: boolean;
    /** Центр на колонке: как её собственный голос (клиент колонки у своего шлюза) — «голос не на связи» на той же строке. */
    voice?: HomeDeviceState;
    /** Пересылка дома для «Внешнего пульта», в списке среди Турбо: «Пересылка» и своё окно. */
    relay?: boolean;
}

/** Комната дома (этап 2): что в ней своё — режим Алисы, громкость, кто отвечает; нет — как во всём доме. */
export interface HomeRoom {
    mode?: PanelMode | null;
    volume?: number | null;
    character?: string | null;
}

/** Пакет в одном списке «Установлено» дома (этап 5а): где он работает — устройство дома. */
export interface HomeAppPlace {
    device: string;
    name: string;
    kind: HomeDeviceKind;
    /** Список этого устройства прочитан сейчас; нет — спит, не пускают или не ответил (`why`). */
    reached: boolean;
    why?: string;
}

export interface HomeApp {
    id: string;
    version?: string | null;
    title: string;
    kind?: PackageKind | null;
    runtime?: string | null;
    enabled: boolean;
    state: string;
    place: HomeAppPlace;
}

/**
 * What the hub runs on (`GET /api/v1/machine`, docs/plans/simpler-hub.md, stage 6a). A speaker's build says only its
 * kind and place; a computer's its system, chip, RAM, free disk, whether it is a laptop and its tier (weak: RAM under
 * 8 GB or free disk under 3 GB; strong: 16 GB of RAM or more with Apple silicon or NVIDIA; normal otherwise).
 */
export type MachineView =
    | { kind: 'station'; place: 'home' | 'own' | 'cloud' }
    | {
          kind: 'computer';
          place: 'home' | 'own' | 'cloud';
          managedBy: string | null;
          app: boolean;
          os: 'mac' | 'windows' | 'linux';
          arch: string;
          chip: string | null;
          ramGb: number | null;
          gpu: 'apple' | 'nvidia' | 'none';
          freeDiskGb: number | null;
          laptop: boolean | null;
          /** What it looks like, for its picture; a hub of an older version does not say it. */
          form?: 'laptop' | 'mini' | 'imac' | 'pc' | null;
          tier: 'strong' | 'normal' | 'weak';
      };

export interface HomeDevices {
    home: { id?: string; name: string };
    centre: string;
    devices: HomeDevice[];
}

// ─── Устройства Турбо (docs/plans/turbo-devices.md, «Пульт») ──────────────────────────────────────────────────────

/**
 * Вещь у места вида сейчас: готова; к компьютеру не подключена; компьютер спит; компьютер не дома (физическое дому
 * тогда не достаётся, решение владельца 6).
 */
export type PluggedState = 'ready' | 'unplugged' | 'asleep' | 'away';

/** Одна вещь вида: «Keystation 49». `id` — с местом (`home-computer:in-2`), у самого шлюза — свой. */
export interface PluggedThing {
    id: string;
    title: string;
}

/** Одно место вида: сам этот шлюз (`place: ''`) или Турбо по его id; `name` — «Mac». */
export interface PluggedPlace {
    place: string;
    name: string;
    cloud: boolean;
    state: PluggedState;
    /** Что подключено там; пока место не готово — что видели последним. */
    instances: PluggedThing[];
}

/** Вид устройств дома («MIDI-клавиатура», «Экран компьютера», «Флешки и диски») со всеми его местами. */
export interface PluggedKind {
    kind: string;
    title: string;
    nature: 'physical' | 'data';
    places: PluggedPlace[];
}

/** `GET /api/v1/home/plugged`: виды дома и спящие компьютеры, которые центр умеет будить. */
export interface PluggedView {
    kinds: PluggedKind[];
    wakeable: string[];
}

/** Вид устройств этого компьютера в «Что этот компьютер даёт дому»: отдан ли он и что подключено сейчас. */
export interface ShareKind {
    kind: string;
    title: string;
    nature: 'physical' | 'data';
    /** Камера, микрофон, устройства-«клавиатуры»: дом получает их, только если включить здесь (решение 3). */
    sensitive: boolean;
    given: boolean;
    /** Как отмечено здесь; null — не трогали, действует умолчание. */
    ticked: boolean | null;
    instances: PluggedThing[];
}

export interface SharesView {
    kinds: ShareKind[];
}

/** Ключ подключения, который показывает этот компьютер (только администратору). */
export interface HelperKeyView {
    key: string;
    addresses: string[];
    outside?: string;
    /** `<адрес> <ключ>` — текст и QR для шлюза. */
    payload: string;
    since?: string;
    name: string;
    /** До когда ключ принимают: 15 минут после того, как открыли «Подключить шлюз». */
    armedUntil?: string;
    port?: number;
    /** Почему связи нет (порт занят): тогда ни QR, ни текста. */
    problem?: string;
}

/** Кому помогает этот компьютер: дом и его шлюзы. `station` — колонка, которую компьютер ведёт сам. */
export interface ClientView {
    id: string;
    via: 'link' | 'key';
    name: string;
    home?: { id: string; name: string };
    ownHome: boolean;
    station?: string;
    gateways: Array<{ id: string; name: string; online: boolean; lastSeen?: string }>;
    gives: Ability[];
    since?: string;
    today?: Partial<Record<Ability, { count: number; avgMs: number }>>;
    /** Только окно: хаб ничего не берёт у этого компьютера, «Помогать хабу» выключено. Шлюз постарше не присылает. */
    window?: boolean;
    /** Хаб, к которому этот компьютер подключился по адресу (docs/plans/self-host.md, 2.1). */
    joined?: boolean;
}

/** Этот шлюз: его имя (данное человеком или по умолчанию) и дом. */
export interface GatewayView {
    id: string;
    name: string;
    defaultName: string;
    named: boolean;
    home: { id: string } | null;
}

/** Что компьютер-помощник даёт колонке 0.11: слух, голос, модель, сообщения через свой бот Telegram. */
export type HelperPart = 'asr' | 'tts' | 'llm' | 'messages';

/** Сколько и как быстро помощник дал колонке сегодня. */
export interface HelperServed {
    day: string;
    asr: { count: number; avgMs: number };
    tts: { count: number; avgMs: number };
    llm: { count: number; avgMs: number };
    messages?: { count: number; avgMs: number };
}

/** Домашний сервер колонки: адрес компьютера, ключ, на связи ли он. */
export interface HomeServerStatus {
    /** Адрес и ключ есть. */
    configured: boolean;
    /** «ПК помогает колонке»: колонка опирается на ПК. Шлюз постарше поля не шлёт — тогда как configured. */
    enabled?: boolean;
    url?: string;
    key: { set: boolean; hint?: string };
    state: 'none' | 'up' | 'down';
    since?: string;
    error?: string;
}

/** Где работает шлюз (/health → placement): кто он, размещение, а у шлюза на колонке — место, память, сервер. */
export interface PlacementHealth {
    role: 'pc' | 'station';
    placement: Placement;
    /** У шлюза на колонке: её имя (из записи компьютера, перенос его приносит) и устройство. */
    name?: string;
    device?: string;
    peerApi: number;
    settingsRevision?: number;
    data?: { freeKb: number; totalKb: number };
    memory?: { rssKb?: number; totalKb?: number; availableKb?: number };
    homeServer?: { url: string; enabled?: boolean; state: 'none' | 'up' | 'down'; since?: string; error?: string; without?: HelperPart[] };
    /** Помощники по порядку и регулятор; шлюз 0.11 их не присылает. */
    helpers?: { away: Away; list: HelperBrief[] };
    voice?: { url: string; pointsTo: 'yandex' | 'gateway' | 'other'; local?: boolean };
    managedBy?: string;
    settingsHome?: 'station' | 'pc';
    /** Колонка: когда компьютер последний раз взял копию её настроек и когда прислал свои. */
    settingsCopiedAt?: string;
    settingsReceivedAt?: string;
    safety?: boolean;
    safetyLast?: { what: string; at: string };
    /** Колонка: проба новой версии из памяти сейчас и последняя, что не удалась (`why`: crashed, rebooted). */
    update?: {
        trial?: { version: string; since: string; until: string; appsPaused: boolean } | null;
        trialFailed?: { version: string; at: string; why: string } | null;
    };
    /** У компьютера: шлюз на колонке, каким его видно. */
    station?: PlacedStation;
    /** Каждая колонка с размещением на этом компьютере. */
    stations?: PlacedStation[];
    /**
     * У компьютера — Турбо дома, чей центр другой компьютер или сервер (по связи, этап 7 плана home-setup-flow): ключ
     * прохода к центру, имя дома, есть ли связь сейчас. Шлюз присылает, только когда центр принимает пульт по связи.
     */
    centre?: LinkCentre;
    /** Mac: macOS не пускает DuoWave в домашнюю сеть (нет «Локальной сети»), его не видят колонки и другие компьютеры. */
    localNetwork?: 'blocked';
}

/** Центр дома для его Турбо по связи: проход `/station/<ключ>/…` идёт к нему обратно по связи. */
export interface LinkCentre {
    /** `link:<id>` — ключ прохода (`?via=`). */
    key: string;
    /** Имя дома. */
    name?: string;
    /** Связь с центром сейчас есть. */
    online: boolean;
}

/** «Как говорить с DuoWave»: через колонку с Алисой или микрофоном этого компьютера (voice-input.ts). */
export type VoiceInput = 'station' | 'computer';

/** Выбор, как его хранит шлюз: `before` — режим, который вернётся вместе с колонкой. */
export interface VoiceInputSetting {
    input: VoiceInput;
    before?: PanelMode;
}

/** Событие ответа в разговоре без колонки (`POST /api/v1/talk`): фразы приходят по одной. */
/**
 * What is done at this moment, for the live line (docs/plans/phone-tasks/README.md, section 5a): the words are the
 * panel's own by `kind`; `site` and `name` are the only words of the hub's. A kind we do not know is said plainly.
 */
export interface Doing {
    kind: 'think' | 'search' | 'fetch' | 'read' | 'edit' | 'execute' | 'connection' | 'plan' | 'write' | 'other';
    site?: string;
    name?: string;
}

export type TalkEvent =
    | { type: 'start'; request: string; by: 'home' | 'cloud' }
    /**
     * A phrase of the answer: `text` cleaned for a voice; `written` the model's text it was cut from, line breaks and
     * Markdown kept (a gateway before it sends none): the chat joins the written pieces as they are.
     */
    | { type: 'phrase'; text: string; written?: string }
    /**
     * A piece of the answer only shown, never said: a screen's details (lists, links, paths, code) after the spoken
     * first part (crates/duowave-brain/src/dialog/voice_part.rs). `phrase.text` is what the voice says.
     */
    | { type: 'details'; written: string }
    /**
     * The phrases from here on are only said (docs/plugins/AUTHORING.md, «Личные слова»): the screen shows `instead` in
     * their place, and their voice is asked for with `private`. `home`: only a voice of the home may say them. `shown`:
     * the phrase was typed and nobody hears its answer, so this screen shows the words while it is open; the hub keeps
     * only `instead`.
     */
    | { type: 'private'; instead: string; home?: boolean; shown?: boolean }
    /**
     * Pictures beside those words (docs/plans/show-in-chat.md, section 6a), for this screen alone: held in the hub's
     * memory until `until`, on no line and in no result.
     */
    | { type: 'given'; things: ResultView[]; until: number }
    /**
     * A tool works: its short name for people in the talk's language (an app's, a connection's, or the language pack's
     * word for one of ours); none when it has none, and the panel says a plain «Смотрю…». Never the tool's id.
     */
    | { type: 'tool'; name?: string }
    /** What is done now, after `tool`, which says the same in the old way. */
    | ({ type: 'doing' } & Doing)
    /**
     * Ответ кончился: `work` — работа, которую фраза начала или дополнила; `asks` — ответ спрашивает (вопрос устройства
     * открыт, микрофон слушает ответ); `remind` — вопрос работы, на который не ответили, спрошенный ещё раз; `dropped` —
     * фраза окна, которую шлюз не принял (docs/plans/audio-interface-2.md, «К2», «К3»).
     */
    | { type: 'done'; said: string; written?: string; by: 'home' | 'cloud'; ms: number; work?: string; asks?: boolean; remind?: string; dropped?: boolean }
    /**
     * «Чутьё» took the phrase as one of the panel's actions on screen (`TalkTurn.screen`, docs/plans/widgets-apps.md,
     * §4, «Commands in any language»): the panel runs it as if its phrase had been said, if it is still on screen.
     */
    | { type: 'action'; id: string }
    | { type: 'error'; message: string };

/** An action on the panel's screen now: its id for this page session and its first phrase, as compared (plain). */
export interface OnScreenAction {
    id: string;
    words: string;
}

/**
 * Откуда фраза (gateway/src/talk/origin.rs): чем открыта — слово-активатор, кнопка, ответ на вопрос, набранный текст —
 * какое слово, кому сказана, кто сказал, где, голосом или текстом.
 */
export interface TalkOrigin {
    activator: 'word' | 'button' | 'answer' | 'text';
    name?: string;
    character?: string;
    who?: string;
    device: string;
    via: 'voice' | 'text';
    /** The chat the phrase was said in: the general chat or a project (`t-…`). */
    thread?: string;
}

/**
 * Что модель потратила на запрос: все круги ответа вместе. Когда сделка ответа закрыта (gateway/src/router) — её место,
 * чем платили (`key`, `plan`, `local`) и доллары по цене дня; у старых запросов этого нет.
 */
export interface RequestTokens {
    input: number;
    output: number;
    cacheRead: number;
    cacheWrite: number;
    rounds: number;
    model: string;
    seat?: string;
    billing?: string;
    /** Миллионные доли доллара; нет — цены нет (или сделки ещё нет). */
    usdMicro?: number;
}

/** Состояние работы (gateway/src/talk/works.rs). */
/** `queued` — ждёт очереди (лимит: две сразу, новая голосом раз в две минуты) и начнётся сама. */
export type WorkState = 'queued' | 'working' | 'paused' | 'ready' | 'unfinished' | 'failed' | 'stopped' | 'interrupted' | 'done';

/** Сказанное работе по ходу («вдогонку»): когда агент его прочёл — галочка на плитке. */
export interface WorkNote {
    text: string;
    at: number;
    origin: TalkOrigin;
    readAt?: number;
}

/**
 * Работа разговора (docs/plans/audio-interface.md, «Запись работы»): от заявки до результата — всё желание, что добавили
 * по ходу, чем кончилось, вопрос, которого ждёт, где просили.
 */
export interface WorkView {
    id: string;
    kind: string;
    face?: DraftFace;
    executor: string;
    /**
     * Система работ, что её ведёт (docs/plans/work-systems.md): `claude-code`, `bb`; нет — свой исполнитель. For an app
     * work: its builder (`workshop`, `agent`, a harness or a system); none while it waits for anyone.
     */
    system?: string;
    /** Начата не здесь, в самой системе руками: тихая, пока за ней не следят. */
    outside?: boolean;
    /** «Следи за этой»: её конец говорится вслух. */
    watched?: boolean;
    /** Своё имя вещи у исполнителя: черновик мастерской. */
    target?: string;
    title: string;
    state: WorkState;
    brief: string;
    /** Новая версия вещи, а не новая вещь. */
    again: boolean;
    notes: WorkNote[];
    /** Строка итога шлюза и что стало с вещью. */
    result?: {
        line: string;
        end?: WorkEnd;
        /** Пересказ результата фонового дела моделью (две фразы). */
        summary?: string;
        /** Результат фонового дела как пришёл (до 64 КБ). */
        data?: string;
        /** The run had ended with it and waited for an answer when it was stopped: not why it stopped. */
        beforeStop?: boolean;
    };
    /** Вопрос работы: когда спрошен вслух и чем кончился — ответили, отказались, промолчали; напомнили ли. */
    question?: {
        /** Its id: every answer names it, so an old button answers nothing. */
        id?: string;
        text: string;
        /** What is asked, alone: `text` says before it who asks. None: `text` names nobody. */
        bare?: string;
        until: number;
        /** The person may answer it elsewhere first: said aloud only from this moment on (ms). */
        aloudAt?: number;
        /** `wait` — работу в рабочей папке держит лимит подписки: подождать или остановить. */
        kind?: 'ready' | 'unfinished' | 'apply' | 'delete' | 'more' | 'wait' | 'budget' | 'permission' | 'plan' | 'signin' | 'hand' | 'cloud' | 'question' | 'account';
        askedAt?: number;
        outcome?: 'answered' | 'declined' | 'silent';
        reminded?: boolean;
        /** Что ещё вопрос лимита предлагает: набор дешевле, другую систему. */
        offers?: WorkOffer[];
        /** Вопрос системы, который ждёт выбор или слова (docs/plans/onboarding-computer.md, часть I). */
        expects?: { kind: 'yes_no' } | { kind: 'choice'; options: string[] } | { kind: 'free' };
        /** Its yes is dangerous: the work's `gives` says whether this screen gives it. */
        dangerous?: boolean;
        /** The sheet before the action (docs/plans/landing-chat-tasks.md §5). */
        sheet?: Record<string, unknown>;
        /** The entry of the plan it holds: a gate (docs/plans/projects-board.md §4). */
        entry?: number;
        /** What kind of gate: `command`, `send`, `pay`, `publish`, `plan`, `limit`, `other`. */
        gate?: string;
        /** «Не сейчас» was said to it: it stays, its reminders stop. */
        laterAt?: number;
    };
    /** The agent's plan of it (docs/plans/projects-board.md §1): its entries and their states. */
    plan?: WorkPlan;
    origin: TalkOrigin;
    /** The work it continues (a handoff, a reply after its end). */
    fromWork?: string;
    /** The task it is a part of (docs/plans/task-threads.md): its first work's id. A hub before the tasks names none. */
    task?: string;
    /** The person's own phrase, as said; `brief` is what the executor got. */
    said?: string;
    /** The language it is asked, done and answered in: the phrase's, else the talk's. Empty for old works. */
    language: string;
    /** When it is to start, ms since the epoch («через минуту …»). */
    dueAt?: number;
    /** What it made or changed: drafts, cards, files, themes, skills. */
    /** Its card of what it found or made so far (docs/plans/projects-board.md, §8): the agent's, or the hub's of a folder work. */
    card?: { title?: string; parts: CardData; spoken?: string; words?: string; at?: number; view?: string };
    made: WorkMade[];
    /** What it has to say on which device, and whether it was said. */
    lines: WorkLine[];
    /** Когда итог прозвучал до конца; нет — ещё не сказан. */
    saidAt?: number;
    tokens: { input: number; output: number; cacheRead: number; cacheWrite: number; rounds: number };
    startedAt: number;
    updatedAt: number;
    endedAt?: number;
    /** Где работа на странице «Работы»: идёт, ждёт в очереди, спрашивает, недавняя. Шлюз до 6а — нет. */
    group?: WorkGroup;
    /** Почему ждёт в очереди. */
    wait?: WorkWait;
    /**
     * Its question holds it while it waits (the hub's `Kind::answers`: a permission, a plan, a limit, a budget, an
     * agent's own question): the strip asks it at once with its buttons. Whatever the kind — nothing here names them.
     */
    holds?: boolean;
    /** Whether this screen gives the yes to its dangerous question. */
    gives?: GivesYes;
    /** Чем занят агент мастерской: thinking, writing, reading, checking, trying, phrase, docs, journal. */
    doing?: string;
    /** Где фоновое дело, словами его исполнителя: шаг инструмента, проценты и слова задачи приложения. */
    step?: string;
    /** Кто отвечает: последний круг идущей работы, иначе её последняя сделка. Только администратору. */
    model?: WorkModel;
    /** Что потратили её сделки. Только администратору. */
    spent?: WorkSpent;
}

/** Where an entry of a work's plan is. «Ждёт вас» is the work's question pointing at the entry, not a state. */
export type PlanEntryState = 'pending' | 'working' | 'done' | 'skipped';

/** One entry of a work's plan: «Найти прямые рейсы». `hub` — the hub's own last entry (a branch to send). */
export interface PlanEntry {
    text: string;
    state: PlanEntryState;
    hub?: boolean;
    /** Its number, which never changes when entries are put in or taken out: the doer's, not shown. */
    n?: number;
    /** The person's words put it there: «от вас» (docs/plans/continuous-talk-b9.md, step 4). */
    yours?: boolean;
}

/** The agent's plan of a work (docs/plans/projects-board.md §1): `done` of `total` count the cut entries too. */
export interface WorkPlan {
    entries: PlanEntry[];
    sub?: string;
    from: 'native' | 'tool' | 'carried' | 'hub';
    done: number;
    total: number;
    at: number;
}

/** A thing a work made or changed (docs/plans/agent-first-decisions.md, stage 1). */
export interface WorkMade {
    kind: 'draft' | 'card' | 'file' | 'widget' | 'game' | 'theme' | 'skill' | 'app' | string;
    id: string;
    title: string;
    at: number;
}

/** A work's line for a device: said, missed (waits for the device's next talk) or dropped, with the reason. */
export interface WorkLine {
    device: string;
    text: string;
    at: number;
    saidAt?: number;
    missed?: string;
    dropped?: string;
}

/** Группа работы на странице «Работы» (docs/plans/router-and-works.md, решение 17). */
export type WorkGroup = 'going' | 'queued' | 'asking' | 'paused' | 'recent';

/**
 * Почему работа ждёт в очереди: busy — идёт столько, сколько можно сразу; soon — новая голосом с этого устройства была
 * меньше двух минут назад, начнётся в `until`; day — десять новых голосом за день; next — её очередь сейчас.
 * `ahead` — сколько работ того же вида ждут перед ней.
 */
export interface WorkWait {
    why: 'busy' | 'soon' | 'due' | 'day' | 'next' | string;
    until?: number;
    ahead: number;
}

/** Кто ответил работе: провайдер, модель, место; `place` — home, mine, cloud (нет — сделки ещё нет). */
export interface WorkModel {
    provider: string;
    model: string;
    seat: string;
    place?: string;
}

/** Сколько потратили сделки работы: доллары — только у сделок с ценой (`unpriced` — сколько без неё). */
export interface WorkSpent {
    deals: number;
    tokens: { input: number; output: number; cacheRead: number; cacheWrite: number };
    usdMicro: number;
    unpriced: number;
}

/** Ответ на вопрос работы кнопкой — тот же, что голосом: «да», «примерить», «нет», «в черновики», «подробнее». */
/** `later`: «Не сейчас» on a gate (docs/plans/projects-board.md §4): the question stays, the work pauses. */
export type WorkAnswer = 'yes' | 'fit' | 'no' | 'park' | 'details' | 'switch' | 'hand' | 'later';

/** Ещё один ответ вопроса лимита (docs/plans/work-systems.md, этап 5): перейти на набор дешевле, передать другой системе. */
export interface WorkOffer {
    kind: 'switch' | 'hand';
    id: string;
    title: string;
}

/** Кому можно передать работу сейчас (docs/plans/course-and-lessons.md, раздел 3): система работ или агент пульта. */
export interface WorkTaker {
    id: string;
    title: string;
}

/** Что сказала передача работы. `asks: 'cloud'` — сначала вопрос про облако: согласие — тот же запрос с `cloud: true`. */
export interface WorkHanded {
    said: string;
    asks?: 'cloud';
}

/** Набор моделей (router/sets.rs): ступени low, mid, high по агенту или системе; работа идёт на mid. */
export interface ModelSet {
    id: string;
    title: string;
    models: Record<string, { low?: string; mid?: string; high?: string }>;
    bundled?: boolean;
}

/** Наборы: все, что есть (три с DuoWave и свои), свои, набор дома по умолчанию. */
export interface SetsView {
    sets: ModelSet[];
    default?: string;
    own: ModelSet[];
}

/** Что система работ умеет (talk/system.rs `Can`). */
export interface SystemCan {
    start: boolean;
    list: boolean;
    steps: boolean;
    tellNow: boolean;
    tellAfter: boolean;
    stop: boolean;
    questions: boolean;
    result: boolean;
    places: boolean;
    open: boolean;
    /** Builds apps in the Workshop (stage 5 of docs/plans/widgets-apps.md). */
    build?: boolean;
    /** Words to a work whose turn is over go on in its own session (docs/plans/agent-sessions.md). */
    goesOn?: boolean;
}

/** Система работ (docs/plans/work-systems.md): кто она, что умеет, готова ли. */
export interface WorkSystemView {
    id: string;
    title: string;
    names: string[];
    plug: string;
    protocol?: string;
    version?: string;
    can: SystemCan;
    ready: { ready: boolean; why?: string };
}

/** Кому поручать работы: система дома по умолчанию и своя у папки (id папки → id системы); нет — DuoWave. */
export interface WorkSystemsSetup {
    default?: string;
    folders?: Record<string, string>;
    /** Выключенные в «Программах с ИИ»: им не уходит ничего, даже по имени. */
    off?: string[];
}

/** Как наша система делает работу (docs/plans/work-systems.md, этап 6): с проверкой или с планом; нет — сразу. */
export type WorkWay = 'review' | 'plan';

/** Ответ на «Что поручать …?»: все работы, работы в её проектах, только когда назову, ничего. */
export type AssignMode = 'all' | 'places' | 'named' | 'off';

/** Плагин DuoWave для Claude Code (works/plugs/plugin.rs): где лежит, чем поставить, чем убрать. */
export interface SessionPluginView {
    dir: string;
    install: string[];
    remove: string[];
    /** Команды, которые обновляют уже поставленный плагин. */
    update: string[];
    /** What the person does inside the program after the commands: its own words for it (Codex: `/plugins`, `/hooks`). */
    inside?: string[];
    /** Claude Code уже знает другой «duowave-local»: его папка. */
    elsewhere?: string;
}

/**
 * Рабочая папка (docs/plans/router-and-works.md, этап 3): папка с git на этом компьютере, где агент делает работы — у
 * каждой своя рабочая копия и своя ветка. `agent` и `model` пусто — место «Исполнитель»; `maxUsd` — бюджет одной работы в
 * долларах (этап 2 роутера; полный бюджет — `budget`);
 * `prepare` — подготовка свежей копии, `checks` — проверки после агента, `allow` — что агенту можно без вопроса.
 */
export interface WorkFolderView {
    id: string;
    name: string;
    path: string;
    kind: string;
    agent?: string;
    model?: string;
    /** Набор моделей папки; нет — набор дома. */
    set?: string;
    maxUsd?: number;
    prepare: string[];
    checks: string[];
    allow: string[];
    /** Ветка, выбранная в папке сейчас. */
    branch?: string;
    /** git отвечает в папке. */
    git: boolean;
    /** Карточка проекта: другие названия, пара строк из CLAUDE.md или AGENTS.md. */
    names?: string[];
    about?: string;
    /** Найдена сама по сессиям агентов и ещё не подтверждена. */
    found?: boolean;
    /** Человек сказал «нет»: голосом не предлагается. */
    hidden?: boolean;
    usedAt?: number;
}

export interface WorkFolderInput {
    name?: string;
    path?: string;
    agent?: string;
    model?: string;
    /** Набор моделей папки; пусто — без своего набора. */
    set?: string;
    maxUsd?: number;
    prepare?: string[];
    checks?: string[];
    allow?: string[];
    names?: string[];
    /** Найденная карточка: true — подтвердить, false — скрыть. */
    confirm?: boolean;
}

/** Готов ли агент: где программа, версия, вошёл ли, чем платит — и почему не готов. */
export interface HarnessReady {
    path?: string | null;
    version?: string | null;
    signedIn?: boolean | null;
    /** Until when the sign-in holds (ms), when the agent says it. */
    signedUntil?: number;
    pays?: string | null;
    not?: {
        why: 'missing' | 'old' | 'unknown' | 'signed-out' | 'no-key' | 'gone' | string;
        install?: string;
        version?: string;
        need?: string;
        detail?: string;
        hint?: string;
    } | null;
}

/** Агент: встроенный Claude Code или поставленный карточкой. У Claude Code — выбранный вход, есть ли ключ, свой путь. */
export interface HarnessView {
    id: string;
    title: string;
    builtin: boolean;
    ready: HarnessReady;
    auth?: 'terminal' | 'key';
    keySet?: boolean;
    pathSet?: string;
    /** Агент карточки: сама карточка и описание. */
    card?: AgentCard;
    description?: string;
    /** It has a sign-in of its own that DuoWave can open in a terminal of the home's computer. */
    ownSignin?: boolean;
    /** DuoWave's plugin in its sessions is older than the one the gateway writes (works/plugs/sessions/plugin.rs). */
    pluginOld?: { heard: string; need: string };
    /** Its sessions tell another DuoWave on this computer: that one's folder of the plugin. */
    pluginElsewhere?: string;
}

/** An agent's own sign-in, as its program says it (works/signin.rs). */
export interface SigninNow {
    signedIn?: boolean | null;
    signedUntil?: number;
    /** The person has to sign in. */
    needed: boolean;
}

export interface ClaudeCodeChange {
    path?: string;
    auth?: 'terminal' | 'key';
    key?: string;
    /** Провайдер «Мозга», чей ключ взять. */
    keyFrom?: string;
}

/** Проверка папки после агента: команда, прошла ли, код, сколько шла, конец вывода. */
export interface FolderCheck {
    command: string;
    ok: boolean;
    code?: number | null;
    ms: number;
    tail: string;
}

/** Работа в рабочей папке, как её ведёт помощник: папка, агент, ветка, копия, сессия, итог. */
export interface FolderWorkView {
    id: string;
    folder: string;
    folderName: string;
    agent: string;
    agentTitle: string;
    model?: string | null;
    title: string;
    task: string;
    branch: string;
    base?: string | null;
    baseCommit?: string | null;
    copy?: string | null;
    billing?: string | null;
    session?: string | null;
    state: 'working' | 'waiting' | 'ready' | 'unfinished' | 'failed' | 'stopped' | 'interrupted';
    why?: string | null;
    waitUntil?: number | null;
    last?: string | null;
    checks?: FolderCheck[] | null;
    checksSkipped: boolean;
    committed: boolean;
    fetched: boolean;
    changed: boolean;
    error?: string | null;
    usdMicro?: number | null;
    runs: number;
    createdAt: number;
    updatedAt: number;
    endedAt?: number | null;
    /** Команда, которой эта сессия открывается в терминале. */
    resumeCommand?: string;
    going: boolean;
}

/** Запуск агента: работа, вдогонку, продолжение. */
export interface FolderRun {
    n: number;
    what: 'work' | 'note' | 'resume';
    model?: string;
    session?: string;
    startedAt: number;
    endedAt?: number;
    outcome?: string;
    deal?: number;
    cut: boolean;
}

/** Шаг журнала запуска — общий для всех агентов (gateway/src/works/harness/mod.rs, `Step`). */
export interface RunStep {
    n: number;
    at: number;
    /** Вызов, которым его начал помощник агента (субагент). */
    parent?: string;
    type: 'begin' | 'says' | 'thinks' | 'tool' | 'plan' | 'usage' | 'retry' | 'limit' | 'denied' | 'asks' | 'chore' | 'cut' | 'end';
    session?: string;
    model?: string;
    billing?: string;
    version?: string;
    prompt?: string;
    text?: string;
    id?: string;
    kind?: string;
    title?: string;
    path?: string;
    command?: string;
    output?: string;
    diff?: Array<{ path: string; old?: string; new: string }>;
    state?: 'pending' | 'in_progress' | 'completed' | 'failed';
    entries?: Array<{ text: string; state: string }>;
    tokens?: { input: number; output: number; cacheRead: number; cacheWrite: number };
    usdMicro?: number;
    used?: number;
    size?: number;
    reason?: string;
    attempt?: number;
    waitMs?: number;
    until?: number;
    tool?: string;
    what?: string;
    allowed?: boolean;
    chore?: 'copy' | 'prepare' | 'commit' | 'fetch' | 'check';
    ok?: boolean;
    outcome?: string;
    error?: string;
}

export interface RunLogView {
    steps: RunStep[];
    /** Откуда читать дальше. */
    next: number;
    /** Запуск идёт: журнал дописывается. */
    going: boolean;
}

/** «Скачать как есть»: сырой файл запуска — что агент печатал, строка за строкой. */
export async function fetchRunRaw(work: string, n: number): Promise<File> {
    return fetchToKeep(`/api/v1/works/${encodeURIComponent(work)}/runs/${n}/raw`);
}

/**
 * Сделка роутера (gateway/src/router/deals.rs): какое место спросило, какая модель ответила и почему, токены, доллары
 * по цене дня и сама цена. Текста фразы и ответа в ней нет.
 */
export interface ModelDeal {
    id: number;
    at: number;
    seat: string;
    via: string;
    provider: string;
    model: string;
    place: string;
    reason: string;
    request?: string;
    work?: string;
    part?: string;
    tokens: { input: number; output: number; cacheRead: number; cacheWrite: number };
    rounds: number;
    ms: number;
    /** Миллионные доли доллара; null — цены нет. */
    usdMicro: number | null;
    price: { input?: number; output?: number; cacheRead?: number; cacheWrite?: number; from: string } | null;
    billing: string;
    outcome: string;
    check?: string;
}

/**
 * Итоги сделок роутера (gateway/src/router/deals.rs, `Sums`): `of` — по чему сложено (`day`, `seat`, `provider`,
 * `model`, `via`, `billing`), дальше суммы. Доллары — только сделок с ценой; `unpriced` — сколько сделок без неё.
 */
export interface DealSums {
    of?: Record<string, string>;
    deals: number;
    tokens: { input: number; output: number; cacheRead: number; cacheWrite: number };
    rounds: number;
    ms: number;
    usdMicro: number;
    unpriced: number;
}

/** Итоги по суточным строкам роутера: строки по `by` и общий итог. */
export interface RouterStats {
    by: string[];
    rows: DealSums[];
    total: DealSums;
}

/** Цена модели, доллары за миллион токенов, и откуда она: manual, provider, snapshot, local. */
export interface ModelPrice {
    input?: number | null;
    output?: number | null;
    cacheRead?: number | null;
    cacheWrite?: number | null;
    from: string;
}

/**
 * Цена модели сейчас (`/api/v1/router/prices/{provider}/{model}`): по ней считается следующая сделка; `written` —
 * вписана руками; `unwritten` — какая была бы без вписанной (провайдера или снимка); `plan` — вход по подписке.
 */
export interface PriceNow {
    provider: string;
    model: string;
    price: ModelPrice | null;
    context?: number;
    written: boolean;
    unwritten: ModelPrice | null;
    plan: boolean;
}

/** Цена, которую вписывают руками: доллары за миллион токенов входа, выхода и кеша. */
export interface PriceWrite {
    input: number;
    output: number;
    cacheRead?: number;
    cacheWrite?: number;
}

/**
 * Как кусок фразы кончает мысль (docs/plans/audio-interface-2.md, «К1. Мысль»): short — сразу («да», «стоп»), plain —
 * обычная пауза, hanging — оборвана на «и…», «чтобы…», wait — «подожди». `waitMs` — сколько ждать тишины после речи;
 * `text` — что добавить к мысли (без «подожди»); `maxMs` — потолок мысли; `parkMs` — сколько ждёт недосказанное.
 */
export interface Thought {
    end: 'short' | 'plain' | 'hanging' | 'wait';
    waitMs: number;
    text: string;
    maxMs: number;
    parkMs: number;
}

/** Почему микрофон открылся сам: спросил «Мозг», строка работы («Делаю…»), «Готово…» с вопросом. */
export type WindowWhy = 'question' | 'work' | 'ready';

/** Фраза в разговор: чем она открыта, где её распознали, скажет ли компьютер ответ вслух. */
export interface TalkTurn {
    text: string;
    /** `call`: a phrase of a call in the line (docs/plans/simpler-hub.md, stage 1), the request's activator «call». */
    via?: 'button' | 'answer' | 'text' | 'call';
    /** Чат, в который сказано: открытый проект; нет — общий чат (docs/plans/own-agent/home-agent.md). */
    thread?: string;
    /** The task said to: its chat goes with it (docs/plans/task-threads.md, section 4). */
    task?: string;
    /** The result the words are about. */
    about?: TalkAbout;
    /** Marks on things, up to 50 (docs/plans/file-marks.md): the words may be none then. */
    marks?: MarkSent[];
    /** The regular task whose page they were said on. */
    timer?: string;
    /** Пульт на телефоне: фраза в чате подписана «Телефон». */
    from?: 'phone';
    /** Для `answer` — почему микрофон слушал сам: фраза закрытого окна. */
    why?: WindowWhy;
    /** Где и чем распознали: `what` — модель слуха (docs/plans/onboarding-computer.md, часть G). */
    heard?: { by: 'home' | 'cloud'; ms?: number; what?: string };
    voice?: boolean;
    fresh?: boolean;
    /** Файлы, добавленные у строки (docs/plans/chat-attach.md): их id из `POST /api/v1/talk/files`, до 5. */
    files?: string[];
    /** Nobody typed it: a card's button, a window of a connection. Such words never allow a dangerous step. */
    ready?: boolean;
    /** Файлы закрытой папки дома, которые человек отдал модели в облаке: один раз, этот файл. */
    given?: string[];
    /**
     * The panel's actions on screen when no phrase on screen took this one (at most 30, the newest first): «Чутьё» may
     * pick one, and the stream then sends `{type: 'action', id}`. A gateway before stage 3 ignores it.
     */
    screen?: OnScreenAction[];
}

/** Вид файла для миниатюры: картинка, документ, другой файл. */
export type FileKindView = 'picture' | 'document' | 'other';

/** Файл, добавленный у строки и ещё не отправленный: значок над строкой. */
export interface HeldFile {
    id: string;
    name: string;
    size: number;
    kind: FileKindView;
    /** Модель чата в облаке: значок говорит «уйдёт модели в облаке». */
    cloud: boolean;
    /** Файл из папки дома, где модели в облаке читать нельзя: значок спрашивает один раз. */
    ask: boolean;
    /** Модель чата сейчас видит картинки: значок картинки говорит «Модель видит картинку». */
    sees: boolean;
    /** Где он лежит, когда его бросили из папки дома. */
    place?: string;
    /** A film the hub cannot cut: the seconds the panel makes its frames at, for a model that sees. */
    frames?: number[];
    /** Where such a film plays from, when the panel has no file of its own. */
    film?: string;
}

/** Файл отправленного сообщения: в чате миниатюрой под словами, нажатие открывает его в «Папках». */
export interface ChatFileView {
    name: string;
    /** Адрес шины: `files/project/Ремонт/смета.csv`, `files/home/Chat/кот.jpg`. */
    address: string;
    size: number;
    kind: FileKindView;
}

/**
 * Файл у строки чата уходит шлюзу (`POST /api/v1/talk/files`, 25 МБ самое большее): XHR, чтобы значок показывал, сколько
 * прошло. `onProgress` — доля от 0 до 1.
 */
export async function uploadTalkFile(file: File, onProgress: (part: number) => void, signal?: AbortSignal): Promise<HeldFile> {
    if (file.size <= WHOLE_FILE) return sendBytes<HeldFile>(`/api/v1/talk/files?${new URLSearchParams({ name: file.name })}`, file, onProgress, signal);
    // A big one goes in pieces: any way to the hub carries a piece, and one that was lost is sent again alone.
    const { id, piece } = await post<{ id: string; piece: number }>('/api/v1/talk/files/begin', { name: file.name, size: file.size });
    try {
        for (let at = 0; ; ) {
            const bytes = file.slice(at, at + piece);
            const from = at;
            const sent = await again(
                () => sendBytes<{ received: number; held?: HeldFile }>(`/api/v1/talk/files/${encodeURIComponent(id)}/piece?at=${from}`, bytes, (part) => onProgress((from + part * bytes.size) / file.size), signal),
                signal,
            );
            if (sent.held) return sent.held;
            at = sent.received;
        }
    } catch (error) {
        del(`/api/v1/talk/files/${encodeURIComponent(id)}`).catch(() => undefined);
        throw error;
    }
}

/** A file up to this size goes whole, in one request: the hub's piece (apps `client::attach::PIECE`). */
const WHOLE_FILE = 8 * 1024 * 1024;

/** Tried again after the network was away for a moment; a refusal in words is not. */
async function again<T>(send: () => Promise<T>, signal?: AbortSignal): Promise<T> {
    for (const wait of [1000, 3000, 9000]) {
        try {
            return await send();
        } catch (error) {
            const refused = error instanceof ApiError && error.status >= 400 && error.status < 500;
            if (refused || signal?.aborted) throw error;
            await new Promise((resolve) => setTimeout(resolve, wait));
        }
    }
    return send();
}

/** Bytes sent with the progress of their way there, which `fetch` does not tell. */
function sendBytes<T>(path: string, bytes: Blob, onProgress: (part: number) => void, signal?: AbortSignal): Promise<T> {
    return new Promise((resolve, reject) => {
        if (signal?.aborted) return reject(new ApiError(0, ''));
        const request = new XMLHttpRequest();
        request.open('POST', gw(path));
        for (const [name, value] of Object.entries(authHeaders())) request.setRequestHeader(name, value);
        request.setRequestHeader('Accept', 'application/json');
        request.upload.onprogress = (event) => {
            if (event.lengthComputable && event.total > 0) onProgress(event.loaded / event.total);
        };
        request.onload = () => {
            if (request.status >= 200 && request.status < 300) {
                try {
                    resolve((JSON.parse(request.responseText) as { message: T }).message);
                } catch (error) {
                    reject(error);
                }
                return;
            }
            reject(new ApiError(request.status, request.responseText));
        };
        request.onerror = () => reject(new ApiError(0, ''));
        const stop = () => {
            request.abort();
            reject(new ApiError(0, ''));
        };
        signal?.addEventListener('abort', stop);
        request.onloadend = () => signal?.removeEventListener('abort', stop);
        request.send(bytes);
    });
}

/** Маленькая картинка файла, что ждёт отправки (`<img src>` ключ входа не передаёт). */
export function fetchHeldPreview(id: string): Promise<Blob> {
    return fetchAudio(`/api/v1/talk/files/${encodeURIComponent(id)}/preview`);
}

/** Маленькая картинка файла из папки дома: для миниатюр отправленных сообщений. */
export function fetchFolderPreview(address: string, size = 160): Promise<Blob> {
    return fetchAudio(`/api/v1/folders/preview?${new URLSearchParams({ address, size: String(size) })}`);
}

/**
 * Разговор с домом из окна дома на компьютере (docs/plans/home-and-devices.md, этап 3): фраза идёт центру через
 * проход, а центра нет на связи (проход ответил 503 или не ответил) — компьютер отвечает сам, по своей копии дома: тот
 * же персонаж и та же память, новое догонит центр. Вне окна дома — как есть.
 */
async function homeFetch(path: string, init: RequestInit, hubOnly = false): Promise<Response> {
    if (!VIA) return fetch(path, init);
    // A line of the hub's chat goes to the hub alone: this computer's own gateway keeps another chat and may have no
    // model, so while the hub is away the line fails with the pass's words (docs/plans/one-interface-later.md, item 1).
    if (hubOnly) return fetch(gw(path), init);
    try {
        const response = await fetch(gw(path), init);
        if (response.status !== 503) return response;
    } catch (error) {
        if (init.signal?.aborted) throw error;
    }
    return fetch(path, init);
}

/**
 * Фраза уходит «Мозгу»; события ответа приходят по мере того, как он пишется; abort — оборвать ответ. `hubOnly` — the
 * chat's typed line: in the hub's window it never falls back to this computer's own gateway.
 */
export async function talk(turn: TalkTurn, onEvent: (event: TalkEvent) => void, signal?: AbortSignal, hubOnly = false): Promise<void> {
    const response = await homeFetch(
        '/api/v1/talk',
        {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'text/event-stream', ...authHeaders() },
            body: JSON.stringify(turn),
            signal,
        },
        hubOnly,
    );
    await readEvents(response, onEvent);
}

/**
 * A voice asked for one phrase apart from the household's choice («Послушать», docs/plans/one-interface.md, stage 10):
 * a card of the computer's catalog by the ids `/api/v1/models` lists (`tts[].id`, `tts[].voices[].id`), or one of the
 * cloud's voices (`cloudVoices`), of the service chosen or of the one named. An own voice speaks only while it is the
 * chosen one (409 otherwise: play its sample);
 * Alice's voice (`modelId: 'yandex'`) never here (409). A gateway before stage 10 ignores it and speaks the household's.
 */
export type SpeechVoice = { modelId: string; voiceId?: string } | { cloud: string; service?: CloudService };

/** Words that are only said: by the home's voice first (`true`), or by no other (`'home'`). */
export type PrivateWords = true | 'home';

/**
 * Фраза ответа своим голосом дома: WAV для динамиков компьютера; with `voice`, in that voice; `private`, a phrase that
 * is only said.
 */
export async function talkSpeech(text: string, signal?: AbortSignal, voice?: SpeechVoice, privately?: PrivateWords): Promise<Blob> {
    const response = await homeFetch('/api/v1/talk/speech', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', ...authHeaders() },
        body: JSON.stringify({ text, voice, private: privately }),
        signal,
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return response.blob();
}

/** «Послушать» at a voice of the common list, whoever has it: its own sample, else the hub's phrase in the home's language. */
export async function choiceSpeech(id: string): Promise<Blob> {
    const response = await fetch(gw('/api/v1/speech/choices/listen'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', ...authHeaders() },
        body: JSON.stringify({ id }),
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return response.blob();
}

/**
 * «Послушать» at a voice of another computer of the home, before it is chosen: the computer says the phrase, or plays the
 * sample of a voice of one's own, and the hub passes the sound on.
 */
export async function computerSpeech(id: string, text: string, voice: { modelId: string; voiceId?: string }): Promise<Blob> {
    const response = await fetch(gw(`${computerPath(id)}/speech`), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', ...authHeaders() },
        body: JSON.stringify({ text, ...voice }),
    });
    if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
    return response.blob();
}

export interface Health {
    status: string;
    build?: BuildInfo;
    /** Как говорят с DuoWave; шлюз постарше его не присылает — тогда через колонку. */
    voiceInput?: VoiceInput;
    /** gateway: отвечаем мы; relay: сессия колонки идёт в Яндекс, мы только журналируем. */
    mode?: 'gateway' | 'relay';
    panelMode?: PanelMode;
    /** «Слух Яндекса» включён; шлюз постарше не присылает. */
    yandexEar?: boolean;
    activeSessions?: number;
    speech?: { vad: string; asr: string };
    dialog?: string;
    /** Шлюз постарше его не присылает: тогда мозг на дашборде — «—». */
    brain?: BrainStatus;
    tts?: string;
    station?: { connected: boolean; lastSeenAt: string };
    placement?: PlacementHealth;
    /** Дом этого шлюза и он сам (имя — как его видят помощники); шлюз 0.11 не присылает. */
    home?: { id: string };
    gateway?: { id: string; name: string };
    skills?: {
        routes: Record<string, string>;
        implemented: Record<string, boolean>;
        served: Record<string, Record<Executor, number>>;
        unsupported: Record<string, number>;
    };
}

export interface SessionSnapshot {
    id: string;
    mode?: 'gateway' | 'relay';
    deviceTag: string;
    remoteAddress: string;
    connectedAt: string;
    closedAt?: string;
    device?: {
        deviceModel?: string;
        firmwareVersion?: string;
        timezone?: string;
        lang?: string;
        platform?: string;
    };
    activeVoiceRequests: number;
    canSpeak: boolean;
    yandexConnected?: boolean;
    events: number;
}

/** Шаги пути вопроса: слух слушает и распознаёт, мозг думает и наводит справки, голос отвечает. */
export type RequestPhase = 'listen' | 'recognize' | 'think' | 'tool' | 'speak' | 'play';
export type RequestStatus = 'active' | 'answered' | 'silent' | 'cancelled' | 'failed';
/** Кто сделал шаг: дома, облако, Яндекс, помощник. */
export type Place = 'own' | 'cloud' | 'yandex' | 'agent';

export interface RequestStep {
    phase: RequestPhase;
    /** мс от начала запроса. */
    at: number;
    /** Сколько шёл; нет — идёт сейчас. */
    ms?: number;
    by?: Place;
    /** Модель, голос или возможность: «gigaam-v3», «claude-haiku-5-5», «Погода». */
    what?: string;
    /** Приложение, что сделало шаг: услышана его фраза или модель позвала его инструмент. Шлюз постарше не пишет. */
    app?: string;
    /** The device of the home that did it, by its id among the home's devices, or `hub`. None: a cloud, Yandex, or an older hub. */
    device?: string;
}

/**
 * Запрос к колонке целиком: от первого звука до последнего слова ответа (gateway/src/core/requests.rs на шлюзе). Слова —
 * text, partial, answer, error — приходят только тому, у кого есть право на журнал.
 */
/** One event of the event log (docs/plans/course-and-lessons.md): `how` says how it is known. */
export interface CourseEvent {
    id: number;
    at: number;
    course: string;
    kind: string;
    who: string;
    how: 'said' | 'seen' | 'told' | 'guessed' | 'given';
    work?: string;
    system?: string;
    folder?: string;
    text?: string;
    data?: Record<string, unknown>;
    ref?: string;
}

/** A course: its events in order, the works it went through; `next` pages on. */
export interface CourseView {
    course?: string;
    /** The steps people read: the kinds the list marks as the story's (crates/duowave-base/src/course/kinds.rs). */
    events: CourseEvent[];
    works: string[];
    next?: number;
    /** The names people read for the systems and agents its events name, by id: who did a step, whom it went to. */
    names?: Record<string, string>;
}

export interface RequestView {
    id: string;
    device: string;
    session?: string;
    kind: 'voice' | 'text' | 'say';
    mode: string;
    status: RequestStatus;
    phase?: RequestPhase;
    startedAt: string;
    ms?: number;
    text?: string;
    partial?: string;
    answer?: string;
    capability?: string;
    /** Кто ответил: own — наш навык, model — модель, yandex, unsupported — пока никто. */
    executor?: string;
    steps: RequestStep[];
    error?: string;
    parent?: string;
    /** Что потратила модель (шлюз постарше не присылает). */
    tokens?: RequestTokens;
    /** Откуда фраза: чем открыта, кто, где. */
    origin?: TalkOrigin;
    /** Как ответило «Мышление», когда ход кончился; нет — отвечало не оно (или шлюз постарше). */
    thinking?: ThinkingLine;
    /** The request on another gateway where Thinking thought this phrase (a Турбо's phrase thought on its hub): this trip
     * is the whole question, that one is folded into it. */
    thoughtIn?: string;
    /** The course it began (docs/plans/course-and-lessons.md): `GET /api/v1/courses/{course}`. */
    course?: string;
    /**
     * What the model said of its own reasoning, when the provider gave it: folded under «Шаги ответа», marked «со слов
     * модели» (docs/plans/landing-chat-tasks.md, «⋯»). The panel's addition: a gateway that does not send it has none.
     */
    reasoning?: string;
}

/**
 * Строка хода «Мышления» (docs/plans/thinking.md, «The turn's line»): варианты, карточка, круги модели, первое слово,
 * ожидания, тень и что человек сделал потом. Ключи — как их пишет шлюз, snake_case. Слов фразы в ней нет: они в
 * самом запросе.
 */
export interface ThinkingLine {
    v: number;
    /** Метка настроек, с которыми шёл ход: числа до правки и после не смешиваются. */
    settings: string;
    variants: { thinking: string; card: string; rounds: string; delivery: string };
    /** Вид устройства (`station`, `computer`…) и слышен ли ответ. */
    kind: string;
    voice: boolean;
    /** Кому сказано, как это узнали (`by`), кто ответил (`as`). */
    agent: { to?: string | null; by: string; as?: string | null };
    /** Шаг быстрого пути, который взял фразу. */
    fast?: string | null;
    card?: ThinkingCard;
    rounds?: ThinkingRound[];
    provider?: string;
    model?: string;
    /** От фразы до первого `say`, готового для речи. */
    first_word_ms?: number;
    budget_ms?: number;
    waits?: Array<{ why: string; expect_ms?: number; at_ms: number }>;
    end: string;
    ms: number;
    /** Что человек сделал потом: `cut`, `repeated`, `answered`, `not_that`, `next`, `quiet`. */
    next?: { after_ms: number; what: string; heard_chars?: number };
    shadow?: ThinkingShadow[];
    /** Ответы «Чутья» за этот ход. */
    sense?: Array<{ kind: string; pick?: string; by: string; ms: number; shadow?: string }>;
}

/** Карточка первого круга: её части в токенах (оценка), группы каталога, инструменты, выбранные группы и откуда выбор. */
export interface ThinkingCard {
    tokens: { tools: number; stable: number; changing: number; history: number };
    groups?: number;
    tools?: number;
    picked?: string[];
    /** `words`, `journal`, `sense`. */
    from?: string[];
}

/** Круг модели: время, первый токен, токены, вызванные инструменты и открытые группы. */
export interface ThinkingRound {
    ms: number;
    first_ms?: number;
    in: number;
    out: number;
    cache_read?: number;
    cache_write?: number;
    calls?: string[];
    /** Группы, что модель открыла сама (`open`): `calendar`, `app:<id>`, `mcp:<id>`. */
    opened?: string[];
    recall?: number;
    tools?: number;
    /** Последний круг: только слова. */
    words?: boolean;
}

/** Вариант в тени: что он сделал бы рядом с живым. У карточки `hit`, `miss` или `none`. */
export interface ThinkingShadow {
    part: string;
    variant: string;
    tokens?: number;
    tools?: string[];
    hit: string;
    decisions?: string[];
}

/**
 * Настройка «Мышления» (docs/plans/thinking.md, «Everything is a setting»): как она действует сейчас (по умолчанию там,
 * где ничего не задано), значения по умолчанию, метка, которую несут строки ходов, и схема, которую читает этот шлюз.
 */
export interface ThinkingSettingsView {
    settings: Record<string, unknown>;
    defaults: Record<string, unknown>;
    mark: string;
    schema: number;
}

/**
 * Числа строк ходов «Мышления» (docs/plans/thinking.md, «Numbers for decisions»): медианы первого слова, кругов и
 * карточки, доли от 0 до 1. Нет значения — не из чего считать. `fast` — сколько ходов взял каждый шаг быстрого пути,
 * `tools` — вызванные инструменты, частые первыми, `settings` — ходы по метке настроек.
 */
export interface ThinkingStats {
    turns: number;
    /** Ходы, на которые ответил мозг; остальные взял быстрый путь. */
    brain: number;
    firstWordMs?: number;
    rounds?: number;
    cardTokens?: number;
    cacheShare?: number;
    hitRate?: number;
    missesPer100?: number;
    cutShare?: number;
    repeatedShare?: number;
    notThatShare?: number;
    waitsPer100?: number;
    fast: Record<string, number>;
    tools: Array<[string, number]>;
    settings: Record<string, number>;
}

/** Как колонку слышно: голосовой канал, её собственные клиенты (микрофон, звонки) или никак. */
/**
 * Таймер для виджета и пилюли: наш на колонке (с именем), её собственный, что поставил Яндекс, или таймер компьютера —
 * его шлюз держит и звенит сам (этап 6 docs/plans/agent-first-decisions.md).
 */
export interface TimerView {
    id: string;
    name?: string;
    /** Секунд всего. */
    seconds: number;
    /** Секунд осталось, когда шлюз ответил. */
    left: number;
    paused: boolean;
    /** Когда прозвенит, мс от эпохи (на паузе — если продолжить сейчас; звенящий — когда пришёл срок). */
    endsAt: number;
    source: 'own' | 'station' | 'computer';
    /** Звенит сейчас (таймер компьютера), пока его не остановят. */
    ringing?: boolean;
}

/** Что играет колонка: наш плеер, приложение само (AirPlay, YouTube) или то, что она сказала о себе (Яндекс). */
export interface NowPlaying {
    device?: string | null;
    source: 'own' | 'station' | 'app' | 'none';
    state: 'playing' | 'paused' | 'stopped' | 'idle';
    title?: string;
    subtitle?: string;
    imageUrl?: string;
    /** FmRadio, Track, FairyTale… */
    kind?: string;
    durationMs?: number;
    positionMs?: number;
    /** Когда заиграло, мс от эпохи. */
    since?: number;
}

export type PlayerCommand = 'pause' | 'resume' | 'next' | 'previous' | 'stop' | 'like' | 'dislike';

export interface StationPresence {
    device: string;
    state: 'voice' | 'alive' | 'reconnecting' | 'offline';
    channels: Array<'voice' | 'microphone' | 'calls'>;
    lastSeen?: string;
    since: string;
}

/**
 * Живой канал шлюза (/api/v1/live/ws): сначала состояние, потом каждое изменение. `subject` у перемены — чья она, когда
 * она одного пакета (`packages.*`: id пакета); `change` — что с пакетом случилось. `station` — сообщение канала колонки
 * со своим шлюзом, которое пересказал шлюз компьютера (у помощника); без `message` — канал колонки потерян.
 */
export type LiveMessage =
    | { type: 'hello'; serverTime: string; presence: StationPresence[]; active: RequestView[]; recent: RequestView[] }
    | { type: 'request'; request: RequestView }
    | { type: 'presence'; presence: StationPresence }
    | { type: 'changed'; name: string; subject?: string; change?: string }
    | { type: 'station'; station: string; message?: LiveMessage }
    | LiveVoice;

/** Что делает ухо приложения этого компьютера (этап 3 аудиоинтерфейса, «К2»): для полосы. */
export type AppVoiceState = 'quiet' | 'listening' | 'recognizing' | 'thinking' | 'speaking' | 'window';

/**
 * Почему ухо не сделало своё (пилюля, docs/plans/voice-pill.md): нет доступа к микрофону, не выбран слух, микрофон
 * молчит, ИИ не ответил за минуту, у компьютера нет голоса, the live model's line broke in a call (`live`) or never
 * opened (`no_live`).
 */
export type VoiceProblem = 'mic' | 'hearing' | 'silent' | 'thinking' | 'voice' | 'live' | 'no_live';

/**
 * Сообщение живого канала об ухе приложения: состояние, уровень, причина окна, сколько ждать, отложенная мысль, что
 * услышано по ходу, какая фраза ответа звучит, почему не вышло и на каком языке слушает слух.
 */
export interface LiveVoice {
    type: 'voice';
    device: string;
    state: AppVoiceState;
    level?: number;
    why?: 'question' | 'work' | 'ready' | 'barge' | 'session';
    wait?: number;
    request?: string;
    parked?: string;
    heard?: string;
    saying?: string;
    problem?: VoiceProblem;
    /** The same in a person's words, where the code does not say it all: why a service does not talk. */
    problemWhy?: string;
    language?: string;
    /** Таймеры компьютера, звенящие первыми: пилюля ведёт отсчёт ближайшего и показывает звенящий со «Стоп». */
    timers?: TimerView[];
    /** Сессия части (`touch`, docs/plans/touch-voice.md): каждая фраза идёт ей, ухо слушает снова после каждой. */
    session?: string;
    /** The part the phrase heard or answered now is said to, in a session or by its key held (`touch`). */
    part?: string;
    /** Where the session's last phrase went while a work acted (docs/plans/continuous-talk.md, А4), until the next one. */
    went?: VoiceWent;
    /** The answer's lines shown and not said (А5, «Отвечать голосом» off), until the next phrase. */
    shown?: string;
    /** The service whose live model hears and speaks in this call («OpenAI»). */
    live?: string;
}

/** `added` into the screen's running work, `queued` behind it, `stopped` it. */
export type VoiceWent = 'added' | 'queued' | 'stopped';

/** Ухо приложения сейчас (`GET /api/v1/talk/voice` → `state`). */
export interface VoiceView {
    state: AppVoiceState;
    why?: string;
    wait?: number;
    request?: string;
    parked?: string;
    note?: string;
    heard?: string;
    saying?: string;
    /** It heard its own words back over its speech: a voice does not cut it until it starts again or the check passes. */
    hearsItself?: boolean;
    problem?: VoiceProblem;
    /** As in `LiveVoice`. */
    problemWhy?: string;
    language?: string;
    /** Таймеры компьютера, как в `LiveVoice`. */
    timers?: TimerView[];
    /** Сессия части, как в `LiveVoice`. */
    session?: string;
    /** As in `LiveVoice`. */
    part?: string;
    /** As in `LiveVoice`. */
    went?: VoiceWent;
    /** As in `LiveVoice`: only to this computer's own panel. */
    shown?: string;
    /** As in `LiveVoice`. */
    live?: string;
}

/** Пилюля полосы поверх окон: её рамка в CSS px и есть ли что показать (`POST /api/v1/talk/voice/strip`). */
export interface StripFit {
    width: number;
    height: number;
    shown: boolean;
    /** Остров раскрыт (не капсула): Escape и щелчок мимо его сворачивают. */
    open?: boolean;
}

/**
 * Голос компьютера (этап 3, «К5»): есть ли у шлюза ухо приложения (`port`), этот ли пульт на этом компьютере
 * (`here`), клавиша для всех программ и занята ли она, выключатели и итог проверки эха.
 */
export interface TalkVoiceView {
    port: boolean;
    here: boolean;
    state: VoiceView;
    key: string;
    keyTaken: boolean;
    /** The app hears the key in every program, the panel's windows too. A gateway before 26.12 has none of the three. */
    keyEverywhere?: boolean;
    /** A modifier alone waits for Accessibility (macOS). */
    keyNeedsAccess?: boolean;
    /** The combination that works beside it (`Alt+Space`). */
    keySpare?: string;
    sounds: boolean;
    /** The talk's sounds' loudness, in percent (a gateway before 06.12 has none: full). */
    soundVolume?: number;
    /** «Метки в звонке» (docs/plans/call-sounds.md): a call's turns are marked with a soft sound. A gateway before 26.12
     * has none. */
    marks?: boolean;
    /** The marks' loudness, in percent. */
    marksVolume?: number;
    bargeIn: boolean;
    strip: boolean;
    word: boolean;
    echo?: { ok: boolean; at: number };
    cancelsEcho: boolean;
    access?: 'granted' | 'denied' | 'unknown';
    busy: boolean;
    wordApp: boolean;
    /** How the key drives a thought (Handy's three modes, 27.11). */
    activation?: KeyActivation;
    /** A tapped thought ends by itself when the person is done (on by default). */
    autoEnd?: boolean;
    /** Микрофоны этого компьютера по именам (ухо приложения их знает); пусто — без уха. */
    inputs?: string[];
    /** Выбранный микрофон; нет — как в системе. С ним эхо гасит не система, а само приложение (`canceller`). */
    input?: string | null;
    /** This computer's speakers and headphones by name (the app's ear knows them); empty without an ear. */
    outputs?: string[];
    /** The output chosen for the voice; none — the system's. */
    output?: string | null;
    /** «Отвечать голосом» (docs/plans/continuous-talk.md, P1): off, the computer shows its answers and says nothing. */
    aloud?: boolean;
    /** «Разговор после ответа» (docs/plans/continuous-talk-b.md, Б2): an answer begins «Разговор»; off by default. */
    afterAnswer?: boolean;
    /** «Новости шагов» (docs/plans/continuous-talk-b9.md, step 5): a work's news said outside «Разговор» too; off by default. */
    stepNews?: boolean;
    /** «Вопросы программ вслух» (docs/architecture/program-sessions.md); none — a gateway that has no such switch. */
    programQuestions?: boolean;
    /** «Различать голоса» (docs/plans/voices-apart.md); none — a gateway that does not tell voices apart. */
    voices?: boolean;
    /** The app's own echo canceller (docs/plans/echo-canceller.md), where the app has one; `trial` — experimental on this
     * system, off until switched on; `works` — it is the one at work, the system does not cancel with this microphone. */
    canceller?: { on: boolean; trial: boolean; works: boolean };
}

export type KeyActivation = 'hold_or_toggle' | 'push_to_talk' | 'toggle';

export interface TalkVoiceChange {
    sounds?: boolean;
    soundVolume?: number;
    marks?: boolean;
    marksVolume?: number;
    bargeIn?: boolean;
    strip?: boolean;
    word?: boolean;
    key?: string;
    activation?: KeyActivation;
    autoEnd?: boolean;
    /** Микрофон по имени из `inputs`; null — как в системе. */
    input?: string | null;
    /** The output by name from `outputs`; null — the system's. */
    output?: string | null;
    aloud?: boolean;
    afterAnswer?: boolean;
    stepNews?: boolean;
    programQuestions?: boolean;
    voices?: boolean;
    canceller?: boolean;
}

export interface UnsupportedEntry {
    at: string;
    device: string;
    capability: string;
    text: string;
    route: string;
    reason: string;
}

export interface RoutesSetting {
    routes: Record<string, string>;
    /** false — кто-то уже менял маршруты из пульта; true — ещё дефолт из ROUTES. */
    isDefault: boolean;
}

/** Магазин моделей: карточки каталога с реальностью поверх. */
export interface AsrCard {
    id: string;
    model: string;
    title: string;
    description: string;
    badge?: string;
    license?: string;
    /** Советуем: показывается в панели «Советуем» (GigaAM v4: RNNT и на компьютере, CTC только на сервере распознавания). */
    recommended?: boolean;
    active: boolean;
    pending: boolean;
    /** Распознавание на этом компьютере: работает ли модель здесь, сколько весит её файл и скачан ли он. */
    local?: { runsHere: boolean; size: number; installed: boolean };
}

/** Распознавание на этом компьютере (docs/plans/speech-servers.md): модель качается, грузится, работает или упала. */
export interface LocalAsr {
    /** Выбранная модель (имя из каталога). */
    model: string | null;
    phase: 'idle' | 'downloading' | 'loading' | 'ready' | 'failed';
    /** Скачивание, пока оно идёт. */
    bytes: number;
    total: number;
    /** Модель, которая распознаёт сейчас (старая, пока новая качается или грузится). */
    serving: string | null;
    /** На чём: metal, cpu…; устройство — «Apple M4 Max». */
    backend: string | null;
    device: string | null;
    error: string | null;
    /** Видеокарта отказала — распознаёт процессор до «Повторить». */
    gpuFailed: boolean;
    /** Перезапуски остановлены после трёх сбоев подряд. */
    paused: boolean;
    installed: string[];
    /** Модель, которую назвал выбор (без выбора — модель по умолчанию), когда вместо неё слушает другая: она не знает
     * языка дома. */
    insteadOf?: string | null;
    /** Язык, для которого распознаёт: ASR_LANGUAGE, иначе язык дома; нет — модель определяет сама. */
    language?: string | null;
    /** Модель, которую нужно скачать для этого языка: здесь его не знает ни одна. Скачивает человек. */
    needs?: string | null;
    /** Слушает интернет (выбрано «через интернет»): модели нет в памяти. */
    resting?: boolean;
}

/**
 * Варианты (docs/plans/onboarding-computer.md, часть F): где слух, мышление и голос работают сейчас, и что нужно
 * каждому варианту. Шлюз постарше этого не знает: 404.
 */
export type VariantId = 'advised' | 'local' | 'cloud' | 'own';
export type PartFix = 'retry' | 'brain' | 'key' | 'voice' | 'windows' | 'cloud' | 'language' | 'duowave' | 'service';

export interface PartNow {
    /** here — на этом компьютере, cloud — через интернет, none — ничего ещё нет. */
    side: 'here' | 'cloud' | 'none';
    title: string;
    state: 'ready' | 'preparing' | 'failed' | 'missing';
    /** Проценты, пока готовится. */
    progress?: number;
    problem?: string;
    fix?: PartFix;
    service?: CloudService;
}

export interface VariantChipView {
    modelId: string;
    voiceId: string;
    title: string;
    installed: boolean;
    active: boolean;
    license?: string;
}

export interface HearingRowView {
    /** Карточка модели: для `activateAsr`. */
    id: string;
    model: string;
    title: string;
    sizeMb: number;
    installed: boolean;
    serving: boolean;
    /** The language's first model; an older gateway does not say. */
    first?: boolean;
    /** Точнее для языка дома. */
    better: boolean;
}

export interface LocalBrainView {
    preset: string;
    title: string;
    baseUrl: string;
    models: string[];
}

export interface VariantsView {
    hearing: PartNow;
    thinking: PartNow;
    voice: PartNow;
    variant: VariantId;
    variants: Array<{ id: VariantId; available: boolean; lacks: string[] }>;
    /** Что уходит с компьютера, одной-двумя фразами. */
    privacy: string;
    bridge: { on: boolean; possible: boolean };
    voices: VariantChipView[];
    hearings: HearingRowView[];
    localBrains: LocalBrainView[];
    language?: string | null;
    /** «В облаке» of the part is DuoWave by subscription: one tap, no key (the owner's decision 4). */
    duowave?: { hearing: boolean; voice: boolean };
}

/**
 * How a person ended a work (`End` of crates/duowave-brain/src/talk/works.rs): the thing went on the desk, onto the
 * try-on, into the drafts, was deleted or taken off; `handback` — «Ответить быстро» gave the phrase back to the face.
 */
export type WorkEnd = 'desk' | 'fitting' | 'parked' | 'declined' | 'removed' | 'handback';

/**
 * Лента «Сейчас» хаба (docs/plans/mobile-app.md, «Протокол клиента»; docs/plans/onboarding-computer.md, часть I): её
 * рисуют и пульт, и телефон — одинаково. Карточка — детали `bus/cards.rs` (cards/card.tsx `CardData`).
 */
export interface ClientCardView {
    id: string;
    /** `timer` — таймер компьютера (этап 6 docs/plans/agent-first-decisions.md): звенящий ждёт «Стоп», идущий — в «Идёт». */
    from: { kind: 'work' | 'app' | 'hub' | 'timer'; id: string; system?: string };
    title: string;
    state: 'asking' | 'going' | 'queued' | 'paused' | 'done' | 'unfinished' | 'failed' | 'stopped';
    card: Record<string, unknown>;
    updatedAt: number;
    /**
     * Одна кнопка строки «Сейчас» (docs/plans/own-agent/home-agent.md, этап 11): первый ответ вопроса, «Стоп»,
     * «Продолжить» на паузе, «Открыть».
     */
    verb?: { text: string; tap: string; with?: unknown };
    /** The task whose run a work is (docs/plans/task-threads.md); a hub before it says none. */
    task?: string;
    /** Проект, в котором попросили; нет — общий чат. */
    thread?: { id: string; title: string };
    /** В чате есть строка этого дела: «Открыть» ведёт в чат (или в проект), иначе — на страницу дела. */
    chat?: boolean;
    /** DuoWave only watches it: it stops in its own window, not from here. */
    watched?: boolean;
    /**
     * How an ended work ended, when a person ended it: the work's `result.end`. The chat says it in the work's head
     * (chat/work.ts): «Ответить быстро» (`handback`) is a quick answer, not a stop (the stage's hand check of 11.12,
     * finding 15). A hub before that check sends none.
     */
    end?: WorkEnd;
    /** A done work left its folder as it was (the work's `result.unchanged`): whether it did its task, its words say. */
    unchanged?: boolean;
    /**
     * Карточка агента у дела (docs/plans/own-agent/result-cards.md): детали `bus/cards.rs`, рисуется под фразой дела.
     * `replied` — слова, которыми на неё ответили: тогда она свёрнута в строку с галочкой. Нет в пилюле поверх окон.
     */
    shown?: ShownCardView;
}

/** Карточка агента у дела: что он нашёл, деталями карточки. */
export interface ShownCardView {
    title?: string;
    parts: Record<string, unknown>;
    replied?: string;
    /** Окно инструмента сервера у дела (MCP Apps): рисуется вместо деталей, пока окно открыто. */
    view?: string;
    /** Слова инструмента: видны, когда окна уже нет («Окно закрыто»). */
    text?: string;
}

/**
 * Чат (docs/plans/own-agent/home-agent.md, этапы 6 и 8): общий чат человека — его и общий чат дома одним разговором —
 * и проекты. Строки пишет шлюз сам: фразу и ответ, вопрос и конец работы (crates/duowave-brain/src/talk/chat.rs).
 */
export interface ThreadView {
    id: string;
    kind: 'main' | 'project';
    title: string;
    /** Папка проекта в домашней папке DuoWave: `Projects/<имя>`. */
    folder?: string;
    archived: boolean;
    createdAt: number;
    updatedAt: number;
    /** Последняя строка, коротко. */
    last?: string;
    /** Его работы, которые ждут человека, и те, что идут. */
    waiting: number;
    going: number;
    /** The line under the project's name (docs/plans/projects-board.md §11). */
    sub?: string;
    /** A project of the whole home (§10). */
    shared?: boolean;
    /** Paused: its works and timers held (§6). */
    paused?: boolean;
    /** Who leads its works: `agent:<id>`, `system:<id>`, `person:<id>` (§7). */
    leader?: string;
    /** The work folder its tasks go to, by id (§11). */
    workFolder?: string;
    /** The person who made it, by id. */
    madeBy?: string;
}

export interface ThreadsView {
    main: ThreadView;
    projects: ThreadView[];
}

/** The state of a board's row, from its current work (docs/plans/projects-board.md §3). */
export type BoardState = 'asking' | 'working' | 'queued' | 'paused' | 'done' | 'failed' | 'stopped' | 'quiet';

/** Who leads a row's works (§7): an agent, a work system or a person. */
export interface BoardLeader {
    id: string;
    kind: 'agent' | 'system' | 'person';
    title: string;
    /** The system's id for its mark; a person's initial. */
    mark: string;
    /** Where a home's own agent stands: the panel names it in its own words (`chat/who.ts`). */
    place?: ChatThought['place'];
}

/** A row of the board: a project, or a task begun outside any project (`w-<task>`, the whole chain of its runs). */
export interface BoardRow {
    id: string;
    kind: 'project' | 'task';
    title: string;
    sub?: string;
    state: BoardState;
    done?: number;
    total?: number;
    work?: string;
    /** Why it waits in the queue: «Начнётся в 18:52». */
    waits?: string;
    /** Who answers its question, when not the reader (§10). */
    answers?: string;
    mayAnswer: boolean;
    leader?: BoardLeader;
    last?: string;
    /** Works under way besides the current one (C8). */
    more: number;
    shared: boolean;
    archived: boolean;
    paused: boolean;
    thread?: string;
    at: number;
}

/** A chip of «Кто ведёт» (C3). */
export interface BoardChip extends BoardLeader {
    ready: boolean;
    leads: boolean;
}

/** A thing the works made (R1). */
export interface BoardMade {
    kind: string;
    id: string;
    title: string;
    at: number;
    work: string;
    workTitle: string;
}

/** What the reader may do with a row. */
export interface BoardCan {
    pause: boolean;
    resume: boolean;
    stop: boolean;
    lead: boolean;
    ruleOn: boolean;
    ruleOff: boolean;
    promote: boolean;
    share: boolean;
    unshare: boolean;
}

/** A row's card (§12): one route gives it whole. */
export interface BoardCard {
    row: BoardRow;
    plan?: WorkPlan;
    work?: WorkView;
    others: WorkView[];
    leaders: BoardChip[];
    results: BoardMade[];
    /** «Открыть папку · 14 файлов»: the project's `output`. */
    files?: { address: string; count: number };
    /** The rule line: `{ "ask.send": false, … }`; none — the home's own rights. */
    rules?: Record<string, boolean>;
    /**
     * The task's own timer (`own`: its title heads the rule line and switches it), else the project's `every` one
     * (the line «Напоминать вслух», docs/plans/projects-board.md §5 and §9).
     */
    timer?: { id: string; title: string; kind: 'own' | 'every'; on: boolean; rhythm: string };
    /** The week of the project's `every` timer: the kit's card, a tile a day and «5 из 7». */
    week?: CardData;
    can: BoardCan;
}

export type BoardAction =
    | { action: 'pause' }
    | { action: 'resume' }
    | { action: 'promote' }
    | { action: 'lead'; to: string }
    | { action: 'rule'; rule: string; on: boolean };

/** A thing by its id and its name. */
export interface NamedView {
    id: string;
    title: string;
}

/** How a task stands, as its row says it (docs/plans/task-threads.md, section 14). */
export type TaskState = 'asking' | 'going' | 'queued' | 'paused' | 'done' | 'failed' | 'stopped' | 'unfinished';

/** What the reader may do with a task from its row. */
export interface TaskCan {
    pause: boolean;
    resume: boolean;
    stop: boolean;
    /** «Ещё раз»: it failed, was stopped or left unfinished. */
    again: boolean;
    /** «Выполнено», and back: what it made is looked over by its person. An older gateway says nothing. */
    check?: boolean;
}

/** A task: the whole chain of its runs as one row, with what it made and how much was said about it. */
export interface TaskRow {
    id: string;
    title: string;
    project?: NamedView;
    state: TaskState;
    /** Of a done one: what it made waits for «Выполнено», or it was said. None: it made nothing to look over. */
    check?: 'waits' | 'passed';
    /** What it asks, is at or ended with; the state's own word is the panel's. */
    line?: string;
    /** What it does at this moment, while it goes: the line's words in place of `line`. */
    doing?: Doing;
    plan?: { done: number; total: number };
    /** The marks it was given, while it goes, and how many of them it told of (docs/plans/file-marks.md, section 4). */
    marks?: { done: number; of: number };
    /** What the order goes by: the start of the run that goes now while it is open, its end after. */
    at: number;
    /** The start of its first run: how long it goes is counted from `at`. */
    startedAt: number;
    endedAt?: number;
    /** The run that stands for it. */
    work: string;
    agent: BoardLeader;
    /** The timer that began it. */
    timer?: string;
    /** Its newest results, and how many there are. */
    results: ResultView[];
    made: number;
    /** New to this person: it ended, or made a thing, and they have not looked at it since. */
    fresh: boolean;
    /** The lines of its talk. */
    said: number;
    /** The reader may open its talk. */
    talk: boolean;
    can: TaskCan;
}

export interface TaskPage {
    tasks: TaskRow[];
    /** The `before` of the next page; none: this is the last. */
    next?: number;
}

/** One run of a task. */
export interface TaskRun {
    work: string;
    at: number;
    endedAt?: number;
    state: TaskState;
    agent: string;
    /** As `BoardLeader.place`. */
    place?: ChatThought['place'];
    /** What was asked of it. */
    words: string;
}

/** A step done on the way: an entry of a run's plan. It stands between the lines by its time. */
export interface TaskStep {
    work: string;
    at: number;
    text: string;
    /** How long it took, ms. */
    took: number;
}

/** What a step of a screen run was; `think` is only of what it does now. */
export type PathKind = 'think' | 'look' | 'act' | 'type' | 'open' | 'guard' | 'ask' | 'said' | 'pause' | 'resume';

export interface PathStep {
    id: number;
    at: number;
    kind: PathKind;
    /** None: the panel's own word for the kind. */
    text?: string;
    /** The app in front, for people. */
    app?: string;
    took?: number;
    state: 'done' | 'failed' | 'waits';
    /** What cannot be undone: `send`, `pay`, `publish`, `delete`. */
    effect?: string;
    reply?: 'yes' | 'no' | 'choice' | 'words';
    answer?: string;
    by?: 'mouse';
}

/** An entry of the plan with what was done in it; with no `text`, what was done before the plan or without one. */
export interface PathStage {
    text?: string;
    state: 'pending' | 'working' | 'done' | 'skipped' | 'left';
    yours?: boolean;
    took?: number;
    count: number;
    /** Only in a path read whole (`api.runPath`). */
    steps?: PathStep[];
}

/** The path of a screen run (docs/plans/screen-path.md): ScreenWave's card in the chat, the phones' too. */
export interface RunPath {
    v: number;
    work: string;
    task: string;
    system: string;
    name: string;
    title: string;
    state: TaskState;
    startedAt: number;
    endedAt?: number;
    /** How long it worked, ms, without the time it stood, at the gateway's moment `asOf`. */
    took: number;
    asOf: number;
    acts: number;
    plan?: { done: number; total: number };
    now?: { kind: PathKind; text?: string };
    stages: PathStage[];
    end?: string;
    /** The steps of a long run that are not kept. */
    cut?: number;
    /** The last screenshot of an ended run (docs/plans/show-in-chat.md, section 8). */
    frame?: ResultView;
}

/** A task's page: its row, its runs, everything it made, the card of its last run. */
export interface TaskView {
    row: TaskRow;
    runs: TaskRun[];
    results: ResultView[];
    card: BoardCard;
    /** The run its program shows in its own window (a session of Claude Code), and the program; none: nothing to open, or not by this person. */
    opens?: { work: string; title: string };
}

/** A task's talk: the lines of the chat and those said inside it, one page, the newest first. */
export interface TaskTalkView {
    lines: ChatLineView[];
    steps: TaskStep[];
    more: boolean;
    kept: boolean;
    /** Its last run as «Сейчас» draws it, with the question it asks. */
    card: ClientCardView;
    /** The Workshop's thing that run makes, and where it stands now: as at a work's card in the chat. */
    draft?: ChatDraft;
    placed?: 'desk' | 'draft' | 'gone' | 'off';
    /** The sheet of that question while it waits; it is not among the lines. */
    sheet?: ChatLineView;
}

/** How a result's file opens in DuoWave, by its name (docs/plans/task-threads.md, section 6). */
export type ResultLook = 'picture' | 'pdf' | 'text' | 'markdown' | 'document' | 'table' | 'sound' | 'film' | 'first' | 'none';

export type ResultKind = 'file' | 'page' | 'card' | 'window' | 'message' | 'widget' | 'game' | 'theme' | 'app' | 'draft' | 'skill' | 'branch';

/** A thing DuoWave made: a file, a page, a card, a connection's window, an answer, a thing of the Workshop. */
export interface ResultView {
    id: string;
    kind: ResultKind;
    title: string;
    /** When the version shown was made. */
    at: number;
    madeBy?: string;
    /** Where a card or a window came from. */
    from?: string;
    project?: NamedView;
    task?: NamedView;
    /** The run that made the version shown. */
    work?: string;
    version: number;
    newest: number;
    /** The reader has not opened it since it changed. */
    fresh: boolean;
    /** The gateway has a small picture of the version shown: of a file, or of a page or a widget as the app took it. */
    small?: boolean;
    /** «Убрать» was tapped: it can still be brought back. */
    removed?: boolean;
    file?: {
        name: string;
        ext: string;
        size: number;
        look: ResultLook;
        /** The gateway makes a small picture of it. */
        small: boolean;
        /** Where it lies in the home's folders; none: only our copy is there. */
        address?: string;
        there: boolean;
        /** A picture's own size in pixels, turned as it is seen: its place is held before it comes. */
        wide?: number;
        high?: number;
    };
    card?: { title?: string; parts: CardData; text?: string };
    /** `reads`: the server says that the tool only reads, so «Обновить» may call it again. */
    window?: { server?: string; tool?: string; at: number; reads: boolean };
    /** The beginning of what it says. */
    text?: string;
    /** The Workshop's draft, or the skill's file. */
    draft?: string;
    /** Shown in the chat (docs/plans/show-in-chat.md) and not moved to «Основное»: it stands under «Из чата». */
    shown?: boolean;
    /** The person's folder still has the file as it was: this version waits for their press. */
    waits?: boolean;
    /** Not kept: only its bytes and words are there, by its `g-…` id, until `until`. */
    passing?: boolean;
    until?: number;
    /** Of an answer an app marked private: on this screen alone. */
    private?: boolean;
}

/** The place of what was shown in the chat: bytes now, the most in GB, and what would go with each size. */
export interface ShownRoomView {
    bytes: number;
    gb: number;
    sizes: Array<{ gb: number; goes: number }>;
    change: boolean;
}

export interface ResultPage {
    results: ResultView[];
    next?: number;
}

/** The sorts of «Результаты». */
export type ResultSort = 'main' | 'page' | 'file' | 'plug' | 'chat' | 'apps' | 'shown';

/** A version of a result: what was asked for it. `name` none: our copy of it is gone. */
export interface ResultVersion {
    version: number;
    at: number;
    words?: string;
    work?: string;
    task?: string;
    name?: string;
    bytes: number;
    /** The SHA-256 of its file, once counted; of a page of several files, of the list of them. */
    hash?: string;
}

/** One result opened, at one of its versions. */
export interface ResultOpened {
    result: ResultView;
    /** The newest first. */
    versions: ResultVersion[];
    task?: TaskRow;
    can: {
        /** «Открыть в…»: this computer's own program takes it. */
        open: boolean;
        /** «Показать в папке»: it lies in a home's folder on this computer. */
        reveal: boolean;
        save: boolean;
        refresh: boolean;
        /** «Вернуть эту». */
        restore: boolean;
        /** «Переименовать», «Убрать», «Вернуть»: whoever leads its task or project, or kept it there. */
        change: boolean;
        /** «Заменить в папке», «Положить рядом», «Вернуть прежний» (docs/plans/file-marks.md, section 10). */
        put: boolean;
        beside: boolean;
        unput: boolean;
        /** «Отметить»: it takes marks. */
        mark: boolean;
    };
    waits?: ResultWaits;
    /** All that were ever made on it, the oldest first. */
    marks: MarkOfResult[];
    /** The number the next one gets. */
    next: number;
}

/** A changed file of the person's own folder that waits for their press. `why`: the words why it is not theirs to press. */
export interface ResultWaits {
    folder: string;
    /** What changed, counted by the hub: up to three, and how many more. */
    rows?: Array<{ was: string; now: string }>;
    more?: number;
    /** The other files of its task that wait too. */
    with?: Array<{ id: string; title: string; version: number }>;
    why?: string;
}

/** The result after a press, and where its copy lies. */
export type ResultPut = ResultView & { put?: { address?: string; name: string } };

/** Words of one look in a document. */
export interface ReadRun {
    text: string;
    bold?: boolean;
    italic?: boolean;
}

export type ReadBlock =
    | { is: 'heading'; level: number; runs: ReadRun[] }
    | { is: 'paragraph'; runs: ReadRun[] }
    | { is: 'item'; level: number; number?: number; runs: ReadRun[] }
    | { is: 'table'; rows: string[][] };

/** A file read for the screen; `cut`: only its beginning. */
export type ReadView =
    | { kind: 'text' | 'markdown'; text: string; cut: boolean }
    | { kind: 'document'; blocks: ReadBlock[]; cut: boolean }
    | { kind: 'table'; sheets: ReadSheet[]; cut: boolean };

export interface ReadSheet {
    name: string;
    rows: string[][];
    /** The number each row has in the sheet; none: 1, 2, 3… */
    numbers?: number[];
}

/** Where a page stands for a while, and what a connection's window is opened with. */
export interface ResultPlace {
    address: string;
    /** Till when, if nobody asks for it again. */
    until: number;
    window?: McpWindowView;
}

/** What words point at, for their bubble. No title: the thing is gone. */
export interface AboutView {
    result: string;
    version: number;
    title?: string;
    kind?: ResultKind;
    /** The words of the place shown in it. */
    place?: string;
}

/** What a phrase is about, as it is sent: a result at a version, and a place in it. */
export interface TalkAbout {
    result: string;
    version: number;
    place?: { text: string; path?: string };
}

/** Where words are said: a chat (none: the general one), a task in it, what they point at. */
export interface TalkAt {
    thread?: string;
    task?: string;
    about?: TalkAbout;
    /** The regular task whose page is open: the words change that one (docs/plans/task-threads.md, section 10). */
    timer?: string;
}

/** A task given on the page «Задачи». */
export interface NewTask {
    text: string;
    /** The chat it belongs to: a project's; none — the general one. */
    thread?: string;
    /** Who takes it; none: the agent the home's tasks go to. */
    agent?: string;
    files?: string[];
    /** Files of a closed home folder given to the model in the cloud, as in a message. */
    given?: string[];
}

/**
 * То, чего ждёт вещь мастерской: ключ или обычная настройка, отмеченная обязательной (`required` манифеста). Поле формы
 * в карточке; значения шлюз не отдаёт.
 */
export interface ChatFieldNeed {
    key: string;
    title: string;
    /** `string`, `number`, `boolean`, `list` (элементы с одинаковыми полями, у каждого свои ключи). */
    type: string;
    description?: string;
    options?: string[];
    secret: boolean;
    /** Права ключа словами сервиса. */
    needs?: string;
    where?: string;
    /** Сервис отказал вписанному ключу: поле просит снова. */
    refused?: { status: number; host: string; text: string; at: number };
    /** Поля элемента списка. */
    fields?: ChatFieldNeed[];
    /** Элементы списка, как они есть сейчас (ключи — маской): форма правит их и отправляет целиком. */
    value?: unknown;
}

/** Черновик мастерской в чате: рисуется живым. */
export interface ChatDraft {
    id: string;
    stage: string;
    face: string;
    nonce: number;
    /** Чего она ждёт: поле на каждое, одной формой. */
    fields: ChatFieldNeed[];
}

export type ChatCardView =
    | {
          kind: 'work';
          work: string;
          title: string;
          /** Состояние, когда строку писали: `working`, `ready`, `done`, `failed`… */
          then: string;
          /** Свёрнута: работу несёт строка ниже, или работы уже нет. */
          folded: boolean;
          card?: ClientCardView;
          draft?: ChatDraft;
          /** Где вещь мастерской сейчас: на столе, только черновик или удалена. Чат идёт за этим, а не за записью работы. */
          placed?: 'desk' | 'draft' | 'gone' | 'off';
          /** Its question stands as a sheet of its own (a `sheet` line): the row says «Ждёт вас» and has no buttons. */
          sheet?: boolean;
          /** The line was the work's question to the person: folded, it says the work asked then. */
          asked?: boolean;
          /**
           * The task's row as it stands now, on the last line of the chat that says a run of it began: it changes in
           * place, whatever is said inside the task (docs/plans/task-threads.md, section 3).
           */
          row?: TaskRow;
          /** At a run's end: what it made, as each thing is now. */
          results?: ResultView[];
          /** The path of a screen run, without its steps, on the line that tells of it first. */
          path?: RunPath;
      }
    /** A run of a task in the task's own talk: its beginning, its question or its end. */
    | {
          kind: 'run';
          work: string;
          /** Its state when the line was written. */
          then: string;
          asked?: boolean;
          /** Who leads it, for people. */
          agent: string;
          /** As `BoardLeader.place`. */
          place?: ChatThought['place'];
          /** At its end: its whole answer, when the line says less. */
          answer?: string;
          /** At its end: what it made, at the version it left. */
          results?: ResultView[];
          /** As the chat's. */
          path?: RunPath;
      }
    | { kind: 'day'; day: string }
    /** Сохранено из формы: названия и слова шлюза (`said`); значения — никогда. */
    | { kind: 'key'; title: string; said?: string }
    /** Файлы сообщения человека (docs/plans/chat-attach.md): миниатюры под его словами. */
    | { kind: 'files'; files: ChatFileView[] }
    | {
          /** Дела на сегодня от приложения (docs/plans/day-offers.md): «Начать» у каждого, «Не сегодня», «Настроить». */
          kind: 'offers';
          /** Приложение: «Настроить» открывает его страницу. */
          app: string;
          title: string;
          day: string;
          items: ChatOfferItem[];
          note?: string;
          /** `resume`: карточка тишины с одной кнопкой «Включить снова». */
          ask?: 'resume';
          /** Ответ, один раз; нет — карточка ждёт. */
          answer?: ChatOfferAnswer;
      }
    /**
     * Окно вызова инструмента под ответом (docs/plans/mcp-apps.md, этап 2): пока `alive`, пульт открывает его
     * (`/mcp-view/<view>`); ушло — слова инструмента и «Окно закрыто».
     */
    | { kind: 'view'; view: string; server: string; tool: string; text: string; alive: boolean }
    /** The sentence that took back what the answer above said was done (docs/plans/agent-first-decisions.md, stage 6). */
    | { kind: 'correction' }
    /** A task of this chat became a project: its talk went there, and the line has the way to it. */
    | { kind: 'promoted'; project: string; title: string }
    /**
     * A line of the outbox (docs/plans/always-on.md, section 5): what an agent, an app or a watch said. `quiet`:
     * «Чутьё» kept it quiet, in the chat with no sound, with «Это надо было сказать». With `card.wish`, a suggested wish
     * and «Да». With `card.ask`, «Распределитель»'s question (section 6) and «Да», «Нет», «Всегда так». `reaction`: the
     * person's answer, once (`answer:yes` for the question).
     */
    | {
          kind: 'outbox';
          id: string;
          source: string;
          quiet: boolean;
          /**
           * `shape`: «Распределитель» asks before the Workshop makes a desk, an app or a service
           * (docs/plans/widgets-apps.md, §4, the careful mode). Such a card has no `agent` key: its text is the hub's.
           */
          card?: { wish?: string; topic?: string; ask?: string; agent?: boolean; title?: string; shape?: ShapeAsked } | null;
          reaction?: string;
      }
    /**
     * A card under an answer (docs/architecture/cards.md, «The sources and their doors»): Thinking's `show_card`, a
     * built-in skill's card (`Outcome.card`), an app's card or a tool server's card. `text` is empty when the words are
     * not kept. With `app`, an app's card: «Открыть», and «Поставить на стол» while `onDesk` is false; an app whose
     * widget is a window sends no parts and gets «Открыть» alone. With `from`, a server's card: the hub's line «из
     * «{from}»». Neither: the character's own card, with no such line.
     */
    | ChatResultCard
    /**
     * The computer's timer under the answer that set it (docs/plans/landing-chat-tasks.md, §4.4). While the timer is
     * there, `card` is the same card «Сейчас» draws (`timer:<id>`, its taps go to `clientTap`). Once it is gone, `end`
     * says how, and `endAt` when it rang: «Прозвенел в 08:17», «Отменён», «Не прозвенел».
     */
    | {
          kind: 'timer';
          timer: string;
          /** As «Сейчас» names it: «Таймер «Чай»», «Таймер на 3 минуты». Kept after the timer is gone. */
          title: string;
          card?: ClientCardView;
          end?: 'rang' | 'cancelled' | 'missed';
          endAt?: number;
      }
    /**
     * The sheet that asks before a step that matters (docs/plans/landing-chat-tasks.md, §5–§7): a line of its own in
     * the work's chat, written when the question is asked. The head and the buttons' words are the hub's.
     */
    | ChatSheetCard;

/** A card under an answer, in its source's own parts. */
export interface ChatResultCard {
    kind: 'result';
    title?: string;
    parts: CardData;
    text?: string;
    /** An app's card: its id, its name for people, and whether it stands on the desk now. */
    app?: string;
    appTitle?: string;
    onDesk?: boolean;
    /** A tool server's card: the server's name for the line «из «…»». */
    from?: string;
}

/** What a sheet is made of (docs/plans/landing-chat-tasks.md, §5). */
export interface SheetView {
    /** «ДиВи хочет оплатить два места»: the hub's «{кто} хочет» and the agent's words. */
    head: string;
    icon?: 'ticket' | 'cart' | 'trip' | 'file' | 'letter' | 'command';
    /** What the step is about: the kit's parts, drawn at the inline size (`items`: at most 2, then «и ещё N»). */
    peek?: CardData;
    /** A mono block in place of a peek: a command the box runs. */
    code?: string;
    total?: { label: string; sum: string };
    /** What is paid from, when the shop's page showed it: «Карта •••• 4821». */
    from?: string;
    /** What the yes does: `allow` lets the step through, `open` opens a thing. The hub's alone. */
    yes: 'allow' | 'open';
    /** What the hub itself knows of the step, for «Подробнее»: [label, value] rows. */
    facts: Array<[string, string]>;
    /** The command is longer than `code` holds: the first of `facts` says how much of it is here. */
    cut?: boolean;
    /** For `yes: open`: the file a work made. `path` is in DuoWave's home folder, `folder` its folder there. */
    file?: { path: string; name: string; folder: string; lines?: string[] };
}

/**
 * Whether this screen gives the yes to a dangerous question (docs/plans/dangerous-yes.md): `here`; `app`, the phone's app
 * around this page, on its own screen; `elsewhere`, at the computer. `unlock` is that app's alone.
 */
export type GivesYes = 'here' | 'unlock' | 'app' | 'elsewhere';

export interface ChatSheetCard {
    kind: 'sheet';
    work: string;
    /** The question's id. */
    ask: string;
    state: 'waiting' | 'yes' | 'no' | 'expired' | 'later';
    sheet: SheetView;
    /**
     * What came of the answer: the hub's first word (`word`, its words in `text`: «Разрешено», «Сделано», «Не вышло»,
     * «Отклонено», «Ответа не было», «Открыто»), the agent's tail after «·» (`tail`), the error's first line (`error`).
     */
    outcome?: {
        word: 'allowed' | 'done' | 'failed' | 'declined' | 'none' | 'opened' | 'saved' | 'later';
        text: string;
        tail?: string;
        error?: string;
    };
    /** A later line of the work came, or the work ended: drawn as its head and its outcome, a tap unfolds it. */
    folded: boolean;
    /** Its yes is dangerous: the home says where it may be given (`gives`). */
    dangerous: boolean;
    /** The id of the question behind it: every answer names it. */
    q?: string;
    gives?: GivesYes;
    /** «Всегда можно» stands under «Подробнее» (an `outward` tool only): `workReply(work, {choice: 1})`. */
    always: boolean;
    /**
     * «Не сейчас» stands right of «Подробнее» (docs/plans/projects-board.md, §4): the question is a gate not put off
     * yet. Missing from an older hub.
     */
    later?: boolean;
    /**
     * A question of its work stands behind it and waits now (the hub's); a file's sheet asks nothing. A narrow window
     * pins only such a sheet. Missing from an older hub: nothing is pinned.
     */
    asks?: boolean;
}

/** Who thought an answer (docs/plans/landing-chat-tasks.md, §1): the line under it. */
export interface ChatThought {
    /** Where: `own` at home, `cloud`, `yandex`, `agent`. */
    by: 'own' | 'cloud' | 'yandex' | 'agent';
    /** `model` (its id in `name`), `skill` (its name: «Погода»), `app` (its name), `agent` (its name). */
    kind: 'model' | 'skill' | 'app' | 'agent';
    name: string;
    /** For an agent: the built-in box («своя машина»), a box on a Турбо, the simple agent in the hub, one by address. */
    place?: 'box' | 'turbo' | 'simple' | 'linked';
}

/** What «Распределитель» asks about before the Workshop makes it (the careful mode of `shape`). */
export type ShapeAsked = 'desk' | 'app' | 'service';

/** Одно дело карточки: «Начать» говорит фразу в его чат, как набранную. */
export interface ChatOfferItem {
    title: string;
    why?: string;
    phrase: string;
    thread: string;
    /** Название проекта; нет — общий чат. */
    threadTitle?: string;
    /** Чат закрыт: в архиве или удалён. Тогда «Начать» нет. */
    closed?: 'archived' | 'gone';
}

export interface ChatOfferAnswer {
    started?: number;
    declined?: boolean;
    resume?: boolean;
    /** Пришла следующая карточка, а на эту не ответили. */
    skipped?: boolean;
    at?: number;
}

export interface ChatLineView {
    id: number;
    at: number;
    who: 'person' | 'character' | 'system';
    text: string;
    /** Откуда фраза: `speaker`, `computer`, `phone`, `telegram`. */
    channel?: string;
    /** Имя колонки, которой сказали: «Кухня». */
    place?: string;
    /** Кто сказал, когда это не вы. */
    by?: string;
    card?: ChatCardView;
    /** How a person's phrase came in (docs/plans/landing-chat-tasks.md, §1): by voice or typed. Old lines have none. */
    via?: 'voice' | 'text';
    /** Who thought the character's answer. Old lines and a work's lines have none. */
    thought?: ChatThought;
    /**
     * What the voice said of the character's answer, apart from `text`, which the chat shows: on a screen only its
     * first part is said. Old lines, a station's and a work's have none.
     */
    voice?: string;
    /**
     * What became of a person's words said into a work (docs/plans/continuous-talk-b9.md, step 5): taken in, made a
     * step of its plan, done. None: words for no work, or an old line.
     */
    went?: 'accepted' | 'placed' | 'done';
    /** The request of a phrase or its answer: «Шаги ответа» read it (`api.request`), «Все шаги» its course. */
    request?: string;
    /** The task it belongs to (docs/plans/task-threads.md, section 2). */
    task?: string;
    /** Said inside the task: the chat's own column does not show it. */
    side?: boolean;
    /** The result the words are about. */
    about?: AboutView;
    /** The marks it carries, each with what became of it; `text` says them in words, `general` what came with them. */
    marks?: MarkView[];
    general?: string;
    /** The result this line was kept as («В результаты»). */
    kept?: string;
    /** This quick answer may go to the task's agent instead: «Передать агенту». */
    give?: boolean;
    /** What the answer shows, at the version that was shown; `text` may be empty then. */
    results?: ResultView[];
    /** What a tool gave and the answer did not show: «Показать снимок». */
    unshown?: { id: string; look: ResultLook };
    /** A program turned off that the answer told of, while it is off: a button to its settings. */
    off?: { id: string; title: string };
}

export interface ChatPageView {
    thread: ThreadView;
    lines: ChatLineView[];
    more: boolean;
    /** Слова хранятся сейчас: память включена и не на паузе. */
    kept: boolean;
}

export interface ClientNowView {
    protocol: number;
    sections: Array<{ id: 'asking' | 'going' | 'done' | string; title: string; cards: ClientCardView[] }>;
}

export interface ClientTapped {
    said: string;
    card?: ClientCardView;
    /** Открыть пульт (на этой работе): ответ даёт только он. */
    open?: 'panel';
    /** «Ответить быстро»: фраза, которую клиент отправляет снова, теперь её отвечает модель лица. */
    again?: string;
}

export interface VariantChange {
    variant?: VariantId;
    hearing?: 'here' | 'cloud';
    voice?: 'here' | 'cloud';
    bridge?: boolean;
}

/** Сервер своего голоса, который ставит и держит приложение (docs/plans/speech-servers.md, этап 5). */
export interface ManagedTts {
    /** missing — не ставился; idle — стоит, свой голос не выбран; ready — работает. */
    phase: 'missing' | 'installing' | 'idle' | 'starting' | 'ready' | 'failed';
    /** Шаг установки: «Ставлю PyTorch». */
    stage: string | null;
    percent: number;
    error: string | null;
    paused: boolean;
    port: number;
}

export interface TtsCard {
    id: string;
    engine: 'yandex' | 'silero' | 'piper' | 'pokka' | 'gigaedge' | 'supertonic' | CloneEngineId;
    /** own — свой голос (отпечаток, «Свои голоса»); character — голос персонажа (ставится вместе с ним). */
    group?: 'own' | 'character';
    /** builtin — рекомендованная карточка витрины; registry — открытый реестр Piper. */
    source?: 'builtin' | 'registry';
    /** Про свой голос: его id в лаборатории, когда снят, образец, пробы, отвечает ли его сервер. */
    own?: {
        id: string;
        createdAt: string;
        refSeconds?: number;
        samples: number;
        engineTitle: string;
        /** Its model in a few words, advised or the closest to the voice: as where a model is chosen. An older hub says none. */
        about?: string;
        recommended?: boolean;
        bestQuality?: boolean;
        serving: boolean;
        /** Другие модели здесь, под которые его можно переснять из его же записей (без новой записи, ~минута). */
        retake?: Array<{ engine: string; title: string }>;
        /** Другая модель есть, а переснять не из чего — почему; тогда записать заново. */
        retakeNone?: string;
    };
    title: string;
    description: string;
    badge?: string;
    license?: string;
    voice?: string;
    size?: string;
    /** Язык голоса: 'ru_RU' у пайпера, 'ru' у закреплённых. */
    locale?: string;
    /** Тяжесть нейросети пайпера: x_low, low, medium, high. */
    quality?: string;
    /** Голоса внутри модели (у силеро пять, у пайпера один) — чем говорит синтез. */
    voices: Array<{ id: string; name: string }>;
    /** Все файлы на диске (у пайпера и его .onnx.json). */
    installed: boolean;
    /** Файл на диске и голосовой сервер его загрузил — только такой голос правда звучит. */
    loaded: boolean;
    active: boolean;
    /** Скачивается отсюда (файлы Silero кладут вручную). */
    downloadable: boolean;
    /** Advised for the home's language on this computer. A gateway before 0.47 says nothing of it. */
    recommended?: boolean;
    /** Готов ли голос здесь: нужна модель или файл, ставится, не пойдёт на этом компьютере. Шлюз постарше не присылает. */
    state?: VoiceState;
    /** Ход установки модели или файла, 0–100 — пока state: installing. */
    progress?: number;
    /** Почему не пойдёт (state: unsupported) или что не так. */
    reason?: string | null;
    /** Чего голосу не хватает: модель или файл. */
    needs?: VoiceNeeds | null;
}

/** Готов ли голос: ready — звучит; needs — нужна модель или файл; installing — ставится; unsupported — не пойдёт здесь. */
export type VoiceState = 'ready' | 'needs' | 'installing' | 'unsupported';

/**
 * Чего не хватает голосу или пакету: модель голоса (engine) или файл голоса (file, Piper и Silero). Один язык у
 * карточек голоса, у персонажей и у каталога пакетов (docs/plans/characters.md, раздел 5).
 */
export interface VoiceNeeds {
    kind: 'engine' | 'file';
    id: string;
    title?: string;
    downloadMb?: number;
    diskMb?: number;
    minutes?: number;
    /** В каталоге: пакет работает и без этого (персонаж говорит запасным голосом). */
    optional?: boolean;
    /** Свой голос, снятый другой моделью: есть записи и та модель стоит — его можно переснять. */
    alternatives?: Array<{ kind: 'reimprint'; engine: string; title?: string }>;
}

/**
 * Отложенный выбор голоса (настройка voice_pending): «Скачать и включить» поставил модель или файл, голос включится,
 * когда они встанут. tight — модель встала, но памяти впритык: ждёт «всё равно»; failed — установка не удалась.
 */
export interface TtsPending {
    modelId: string;
    voiceId?: string | null;
    title?: string | null;
    /** waiting — ждёт модель, файл или снимок; tight — памяти впритык; failed — не вышло. */
    state: 'waiting' | 'installing' | 'tight' | 'failed' | string;
    /** Чего ждёт: модели (engine), файла голоса (file) или снимка голоса (imprint). */
    /** `title` — имя модели для людей («CosyVoice 3»), когда шлюз его знает. */
    waitFor?: { kind: 'engine' | 'file' | 'imprint' | string; id: string; title?: string | null } | null;
    progress?: number;
    /** Что идёт сейчас словами: «Скачиваю веса модели · 603 из ~2 300 МБ · 1,2 МБ/с» (п. 66). */
    detail?: string | null;
    reason?: string | null;
    /** ОЗУ впритык числами (МБ): `reason` шлюз пишет из них на языке пульта. */
    memory?: { kind: 'pressure' | 'swap' | 'video' | 'reserve' | 'short'; freeMb?: number; needMb?: number; reserveMb?: number } | null;
    needs?: VoiceNeeds | null;
    since?: string;
}

export interface DownloadState {
    id: string;
    state: 'downloading' | 'done' | 'error' | 'canceled';
    bytes: number;
    total: number;
    error?: string;
}

export interface ModelsView {
    asr: AsrCard[];
    tts: TtsCard[];
    /** Что говорит сейчас, по id каталога; modelId 'yandex' — голос Алисы. */
    ttsActive: { modelId: string; voiceId: string };
    /** Чей голос выбран — о нём предупреждает «Свой». */
    voice: 'yandex' | 'own';
    /** Чей голос звучит с режимом. */
    speaking: 'yandex' | 'own';
    mode: PanelMode;
    asrLoaded: string | null;
    /** Распознавание на этом компьютере; нет — распознаёт сервер. */
    localAsr?: LocalAsr;
    /** Сервер своего голоса (Silero и Piper), который держит само приложение; нет — свой сервер или никакого. */
    ttsManaged?: ManagedTts;
    /** Голосовой сервер отвечает. */
    ttsUp: boolean;
    downloads: DownloadState[];
    canRestart: boolean;
    ownVoiceServer: boolean;
    restarting: 'asr' | 'tts' | null;
    /** Голос, который включится, когда встанет его модель или файл; нет — ничего не ждёт. */
    ttsPending?: TtsPending | null;
}

/** Модели, которыми снимают отпечаток голоса. */
export type CloneEngineId = 'omnivoice' | 'cosyvoice3' | 'voxcpm' | 'voxtream3';

export interface VoiceLabEngine {
    id: CloneEngineId;
    title: string;
    about: string;
    license: string;
    recommended: boolean;
    /** Ближе всех к голосу, но медленнее советуемой. */
    bestQuality?: boolean;
    status: 'ready' | 'installing' | 'missing' | 'unsupported';
    /** Где здесь звучит её голос: видеокарта Мака, NVIDIA или процессор. */
    device?: 'mps' | 'cuda' | 'cpu';
    slow?: boolean;
    reason?: string;
    diskGb: number;
    /** Сколько памяти нужно отпечатку и серверу голоса здесь, МБ (замер прошлого раза или оценка). */
    needMb: { imprint: number; serve: number };
    ready?: { device: string; source: 'bench' | 'download' };
}

export interface VoiceLabTake {
    n: number;
    seconds: number;
    levelDb: number;
    noiseDb: number;
    snrDb: number;
    peakDb: number;
    clipping: number;
    verdict: 'good' | 'short' | 'quiet' | 'noisy' | 'clipped';
    passage?: number;
    at: string;
}

export interface OwnVoice {
    id: string;
    name: string;
    engine: CloneEngineId;
    device?: string;
    createdAt: string;
    refSeconds?: number;
    snrDb?: number;
    rtf?: number;
    samples: Array<{ n: number; text: string; seconds: number }>;
    takes: number;
    chosen: boolean;
}

export interface VoiceLabJob {
    id: string;
    kind: 'install' | 'imprint';
    engine: string;
    state: 'running' | 'done' | 'error' | 'stopped';
    stage: string;
    label: string;
    percent: number;
    log: string[];
    memoryMb?: number;
    peakMb?: number;
    limitMb?: number;
    error?: string;
    reason?: string;
    startedAt: string;
    finishedAt?: string;
    result?: { voiceId?: string; device?: string; peakMb?: number; rtf?: number };
}

export interface VoiceLabView {
    available: boolean;
    reason?: string;
    platform?: { summary: string; os: string; gpu: 'apple' | 'nvidia' | 'none'; uv: boolean; checkedAt: string };
    engines: VoiceLabEngine[];
    draft: { takes: VoiceLabTake[]; seconds: number };
    voices: OwnVoice[];
    job?: VoiceLabJob;
    /** Память Мака: впритык, когда свободное минус запас колонки меньше, чем нужно модели. */
    memory: {
        totalMb: number;
        poolMb: number;
        reserveMb: number;
        pressure: 'normal' | 'warn' | 'critical';
    };
    servers: Partial<
        Record<CloneEngineId, { up: boolean; starting: boolean; device?: string; error?: string; memoryMb?: number; peakMb?: number }>
    >;
    passages: string[];
}

/** Карточка характера: что на ней написано и какой текст она применяет. */
export interface PersonaPreset {
    id: string;
    title: string;
    description: string;
    badge?: string;
    text: string;
}

/** Характер Алисы: текст, которым говорит сейчас, и карточки на выбор. */
export interface PersonaInfo {
    persona: string;
    /** id карточки, чей текст говорит; null — свой характер. */
    activePreset: string | null;
    source: 'panel' | 'file' | 'default';
    presets: PersonaPreset[];
}

/** Вид пакета: плагин (код в шлюзе), приложение (своя программа рядом), персонаж и тема (данные без кода). */
/** `recipes`: «Рецепты», data only, a system package every builder reads (docs/plans/widgets-apps.md, §3). */
export type PackageKind = 'plugin' | 'app' | 'character' | 'theme' | 'agent' | 'recipes' | 'skill' | 'set';

/**
 * Карточка агента (вид пакета `agent`, docs/plans/router-and-works.md, 7б): какую программу поставить и как, как её
 * запустить по ACP, как войти; `asks: false` — в этом режиме агент делает всё без вопросов; `terms` — его условия.
 */
export interface AgentCard {
    site?: string;
    terms?: string;
    program: { name: string; install?: string; check?: string[]; minVersion?: string };
    acp: { command: string[]; protocol: number };
    signin: { check?: string[]; hint?: string };
    /** Its sessions a person begins by hand, told by DuoWave's plugin for it (docs/plans/agent-sessions.md). */
    sessions?: { tongue: string };
    model: { choose: boolean; via: string };
    resume?: string;
    asks?: boolean;
    /** Блок системы работ (docs/plans/work-systems.md, «The system card»): какая команда что делает. */
    system?: SystemBlock;
}

/** Блок `system` карточки: глаголы — команды программы; пульт показывает по ним, что система умеет. */
export interface SystemBlock {
    plug: string;
    contract?: number;
    names?: Record<string, string[]>;
    ready?: { run: string[] };
    places?: { run: string[] };
    start?: { run: string[] };
    list?: { run: string[] };
    status?: { run: string[] };
    tell?: { run: string[]; when?: Record<string, string> };
    stop?: { run: string[] };
    result?: { run: string[] };
    open?: { run: string[] };
}

/** A package just installed from the catalog: `rightsLater` — its rights were not given with it (outside the home). */
export type InstalledPackage = PackageView & { rightsLater?: boolean };

/** Пакет, который стоит на шлюзе (GET /api/v1/packages), любого вида. */
export interface PackageView {
    /** Движок: людям пульт пишет не вид, а где работает — в шлюзе (js, wasm), на компьютере (process), в сети (mcp). */
    runtime?: 'js' | 'wasm' | 'mcp' | 'process' | 'node' | null;
    kind?: PackageKind | null;
    id: string;
    title: string;
    description?: string | null;
    /** Версия, что работает, или новейшая найденная, пока пакет выключен. */
    version?: string | null;
    versions: Array<{ version: string; problems: string[] }>;
    enabled: boolean;
    /** off, ready, loaded, error, safeMode — для плагинов. */
    state: string;
    loaded: boolean;
    problem?: string | null;
    permissions: string[];
    /** У каждого в нём своё: ему говорят, кто из дома его открыл (`personal`, plugins/person.rs). */
    personal?: boolean;
    /** The services of «Подключения» it signs in to with the person's own account: `telegram`. */
    connects?: string[];
    runs: string[];
    /** Где работает для этого шлюза: приложение и для колонки, и для компьютера на шлюзе колонки — `station`. */
    place?: CatalogPlace | null;
    calls: number;
    errors: number;
    lastError?: { at: string; message: string } | null;
    lastCallAt?: string | null;
    /** Откуда: из каталога или поставлен руками. Шлюз постарше не присылает. */
    source?: 'catalog' | 'local' | 'bundled' | 'system';
    /** Проверен нами: всё из нашего каталога; поставленное руками и из чужих каталогов — нет. */
    verified?: boolean;
    license?: string | null;
    /** Кто сделал (`author` манифеста). Шлюз постарше не присылает. */
    author?: PackageAuthor | null;
    /** Откуда пакет — от этого зависят кнопки: системный не выключить, встроенный не удалить, свой — всё. */
    origin?: PackageOrigin;
    /** Плагин с prefer: home на колонке с сервером: где он работает сейчас. */
    runsAt?: 'home' | 'here' | null;
    /** «Лицо» приложения, чей код Турбо не поставил, — его словами: версия здесь в силе, а на Турбо другая или никакой. */
    turbo?: string;
    removable?: boolean;
    canDisable?: boolean;
    editable?: boolean;
    /** Его часть пульта, пока он включён. */
    panelModule?: string | null;
    panelStyles?: string | null;
    /**
     * Поля настроек из манифеста со значениями: пульт рисует форму сам. Секрет (`secret: true`, ссылка с ключом
     * внутри) заданным приходит маской «••••••»: значение шлюз не отдаёт, а та же маска при сохранении оставляет прежнее.
     */
    settings?: Array<{
        key: string;
        type: 'string' | 'number' | 'boolean' | 'secret';
        title: string;
        description?: string;
        default?: unknown;
        options?: string[];
        value?: unknown;
        secret?: boolean;
        /** Приложение работает и без неё: пульт пишет «можно не заполнять». */
        optional?: boolean;
        /** Права ключа словами сервиса и где его взять (docs/plans/app-key-rights.md). */
        needs?: string;
        where?: string;
        /** Сервис отказал ключу после того, как его вписали. */
        refused?: { setting: string; status: number; host: string; text: string; at: number };
    }>;
    /** Что плагин даёт шлюзу. */
    contributes?: { phrases: string[]; tools: string[]; media: string[]; events: string[]; panel: boolean; themes: boolean };
    /** Сколько плагин просит: память — это лимит, место — его хранилище. */
    budget?: { memoryMb: number; storageMb: number; filesMb?: number; tasks?: number } | null;
    /** Пока код загружен: сколько держит движок, байты. */
    memory?: { allocated: number; used: number; limit: number } | null;
    /** Его хранилище kv, байты. */
    storageUsed?: number;
    /** Обязательные личные настройки, которые ещё не вписаны (ключ), их названия (`title`): плитка — «ждёт ключ». */
    waits?: string[];
    /** Выключено хабом ради другого того же рода (подключения, слова-активатора): его название. Только пока выключено. */
    offFor?: string;
    /** The word it wakes the home by: an app's own, or a character's from its package. None from a hub before 0.44.0. */
    word?: PackageWord;
    /** Тексты, которые приходят отдельно от приложения: какие здесь (`null` — ещё не пришли) и обновляются ли сами. */
    content?: { version: string | null; auto: boolean } | null;
}

/** The word a package wakes the home by, as the hub says it (src/plugins/words.rs). */
export interface PackageWord {
    /** The word as people say it, in the home's language. */
    title: string;
    /** The home is called by it now. */
    listens: boolean;
    /** A character's word: the app that hears it. None: nothing here can hear it yet. */
    by?: string;
    /** A character's word that a person switched off: the choice of the character does not bring it. */
    leftOff?: boolean;
}

/** Вид пакета по тому, откуда он: системный, встроенный (в сборке шлюза), свой, из каталога. Ставит шлюз. */
export type PackageOrigin = 'system' | 'bundled' | 'user' | 'catalog';

/** Часть пульта включённого плагина: что загрузить (GET /api/v1/packages/panel). */
export interface PanelPart {
    id: string;
    title: string;
    version: string;
    /** Where it came from: a built-in app waits in the menu's setup (shell/app-places.ts). None: an older hub. */
    origin?: PackageOrigin;
    /** What it says of its place in the menu (`contributes.panel.menu`); `false`, never offered. */
    menu?: false | PartMenu;
    /** Its picture from the catalog, for its row and its cell. */
    picture?: string;
    /** How many new things wait in it for whoever asks. Zero: it counts, nothing waits; none: it does not count. */
    badge?: number;
    /** A personal app that somebody else installed: it takes no place in this person's menu by itself. */
    others?: boolean;
    module?: string | null;
    styles?: string | null;
    settings?: Record<string, unknown>;
    /** Карточки приложения (`contributes.panel.cards`): данные от его функции, рисует пульт (src/cards). */
    cards?: CardSpec[];
    /** Не вписанный обязательный ключ: плитки приложения — «ждёт ключ». */
    waits?: string[];    /** Ключи, которым сервис отказал после того, как их вписали: плитки — «ключ отказал». */
    refused?: string[];
    /** Its `window.html` (`contributes.panel.window`): an MCP Apps page, a screen and/or a desk tile (mcp-view/app-window.tsx). */
    window?: PanelWindow;
    /** The languages the app speaks (its manifest's `languages`), for its window's `duowave_language`. */
    languages?: string[];
}

/** What an app says of its place in the menu (docs/plans/app-places.md, «The model»). */
export interface PartMenu {
    /** A short name for the dock. */
    short?: string;
    /** Its page takes the whole place between the top bar and the dock and scrolls itself. */
    fill?: boolean;
    /** It asks for the bottom at its install; the hub says it only of an app of the signed catalog. */
    dock?: boolean;
    /** The tab of its page that holds its settings. */
    settings?: string;
}

/** An app's HTML window as the gateway offers it: the page's path, its icon, a screen, a tile. */
export interface PanelWindow {
    /** `ui://<app id>/window.html`. */
    uri: string;
    /** `/app-window/<id>/<version>`: the page with its content policy. */
    page: string;
    icon?: string;
    screen: boolean;
    /** A desk tile: the size it lands in and the sizes it takes (docs/plans/desk-widgets.md); no `sizes`, the old three. */
    tile?: { size: 'small' | 'wide' | 'tall' | 'large'; sizes?: Array<'small' | 'wide' | 'tall' | 'large'>; initial: boolean };
    prefersBorder?: boolean;
}

/** Карточка приложения в манифесте: какую функцию звать за данными, как называется, какого размера. */
export interface CardSpec {
    id: string;
    title?: string;
    /** Функция из contributes.panel.calls, что отдаёт карточку. */
    function: string;
    /** On the desk: `small` is small, `large` wide, `wide` and `tall` as said (docs/plans/desk-widgets.md). It takes all four. */
    size?: 'small' | 'wide' | 'tall' | 'large';
    /** Перечитывать раз в столько секунд (не чаще раза в 10 с); без него — с переменами своего пакета. */
    refreshS?: number;
    /** Стоит на столе сразу. */
    initial?: boolean;
    icon?: string;
    /**
     * Drawn without its `look`, in the theme: an older «Примерка»'s pick «Просто, в теме» (the pick went away,
     * docs/plans/desk-widgets.md, decision 8; an app may still say it).
     */
    plain?: boolean;
}

// ——— Шина «Связи» (docs/plans/bus.md; gateway/src/bus) ———

/** Ступень связи: не знает, видит, слышит, зовёт (у файлов — читает), правит. */
export type BusLevel = 'none' | 'see' | 'listen' | 'call' | 'edit';

/** Роль человека: кто видит папку. */
export type FolderRole = 'admin' | 'member' | 'guest';

/** Слово дома о папке (gateway/src/bus/providers/files/rules.rs). */
export interface FolderRule {
    address: string;
    /** Где подключённое на этом компьютере (видит администратор). */
    path?: string;
    how?: 'drive' | 'dropped' | 'picked';
    remember: boolean;
    write: boolean;
    roles: FolderRole[];
    model: boolean;
    speak: boolean;
    remote: boolean;
    addedAt?: string;
}

/** Папка домашней папки DuoWave для пульта. */
export interface FolderView {
    address: string;
    name: string;
    kind: 'home' | 'content' | 'attached' | 'project';
    /** Она на месте: подключённую могли вынуть. */
    here: boolean;
    path?: string;
    rule: FolderRule;
    /** Приложения, которые до неё дотягиваются (видит администратор). */
    apps?: Array<{ id: string; title: string; level: BusLevel }>;
}

/** Что можно подключить одним нажатием: флешку или папку, брошенную на окно. */
export interface FolderOffer {
    id: string;
    kind: 'drive' | 'dropped';
    name: string;
    at: string;
}

/**
 * Ключ движка показа к одному файлу (gateway/media, «Один движок показа» в docs/plans/feed.md): адрес для `<img>`,
 * `<video>`, `<audio>` без ключа входа, что это за файл и сколько длится. Нет ключа — `error` словами.
 */
export interface MediaLink {
    /** Адрес шины: `files/home/Photos/кот.jpg`. */
    address: string;
    /** Имя в папке, когда спрашивали страницу папки. */
    name?: string;
    /** `/media/v/<ключ>` на шлюзе: `?size=<px>` — фото меньше или кадр видео. */
    url?: string;
    key?: string;
    kind?: 'image' | 'video' | 'audio' | 'model';
    mime?: string;
    /** Браузеры показывают его как есть; HEIC и TIFF — только уменьшенными. */
    shown?: boolean;
    title?: string;
    size?: number;
    /** Секунды — когда спрашивали `probe` и заголовок файла их знает. */
    duration?: number;
    expiresInS?: number;
    error?: string;
}

/** Что спросить у движка показа: файлы по адресам — или страницу одной папки по именам, одним письмом шины. */
export interface MediaLinksAsk {
    app?: string;
    addresses?: string[];
    folder?: string;
    names?: string[];
    probe?: boolean;
}

/** Окно на экране компьютера (gateway/src/screen): фото, видео или звук, временное или оставленное. */
export interface ScreenWindow {
    id: string;
    title: string;
    kind: 'image' | 'video' | 'audio' | 'model';
    /** Ссылка шлюза: /media/v/<ключ> (один движок показа). */
    url: string;
    from?: string;
    kept: boolean;
    paused: boolean;
    openedAt: string;
}

/** A desk widget on this computer's screen (crates/duowave-apps/src/screen/floats.rs): its own window of the app. */
export interface FloatWidget {
    id: string;
    widget: string;
    title: string;
    /** The home's centre it is read through (`?via=`); none — this computer's own home. */
    via?: string;
    /** Over the windows («Поверх окон») or on the desktop under them («Под окнами»). */
    layer: 'top' | 'desktop';
    /** «Закрепить место»: not dragged. */
    locked: boolean;
    /** Its size on the desk when it was put on the screen: its window opens in that box. None from before the sizes. */
    size?: WidgetSize;
}

export interface FloatsView {
    /** This panel can put a widget on the screen: it is on this computer, and the DuoWave app is here. */
    available: boolean;
    widgets: FloatWidget[];
}

export interface ScreenView {
    available: boolean;
    windows: ScreenWindow[];
}

export type ScreenAction = 'keep' | 'temporary' | 'close' | 'pause' | 'resume' | 'ended';

/** What the computer's own player plays (crates/duowave-brain/src/skills/media/here.rs): radio, music, tales. */
export interface HerePlayerItem {
    playId: string;
    url: string;
    /** HLS or MP3 (any file or stream an <audio> takes itself). */
    format: string;
    title: string;
    subtitle?: string;
    imageUrl?: string;
    kind: string;
    offsetMs: number;
}

export interface HerePlayerView {
    available: boolean;
    item: HerePlayerItem | null;
    paused: boolean;
    /** 0–10. */
    volume: number;
    muted: boolean;
    /** The computer listens or speaks: the music goes quieter. */
    ducked: boolean;
}

/** The player page's word of what it plays; relay: it cannot play the stream itself, the gateway's way is asked. */
export type HerePlayerWord = 'started' | 'finished' | 'failed' | 'relay';

export interface FoldersView {
    home?: string;
    visible: boolean;
    /** Турбо, чьи папки — тоже папки дома: в списке папки здесь видны и его файлы. */
    turbo?: string;
    attach: boolean;
    pick: boolean;
    local: boolean;
    /** Наши ответы говорит голос Алисы — его озвучивает Яндекс. */
    yandexVoice: boolean;
    /** Модель «Мозга» в облаке. */
    cloudModel: boolean;
    folders: FolderView[];
    offers: FolderOffer[];
    notes?: string[];
}

/** Строка списка папки. */
export interface FolderItem {
    name: string;
    address: string;
    folder: boolean;
    kind: 'folder' | 'image' | 'text' | 'pdf' | 'doc' | 'audio' | 'video' | 'model' | 'other';
    size: number;
    modified?: string | null;
    /** Где лежит, когда папка дома есть и на Турбо: его имя для людей (`HouseFiles`). */
    placeName?: string;
}

export interface FolderPage {
    items: FolderItem[];
    total: number;
    next: number | null;
}
/** Режим: «Отдельно», «По правилам», «Свободно». */
export type BusMode = 'isolated' | 'rules' | 'free';
/** Кто поставил связь: владелец руками, «да» на вопрос, «нет» на вопрос, установка. */
export type BusLinkSource = 'owner' | 'answer' | 'refused' | 'install';

export interface BusParticipant {
    address: string;
    title: string;
    private?: boolean;
    owner?: string | null;
}

export interface BusHandle {
    name: string;
    level: BusLevel;
    title?: string | null;
    danger?: string | null;
    private?: boolean;
    needs?: string | null;
}

export interface BusLink {
    from: string;
    to: string;
    level: BusLevel;
    source: BusLinkSource;
    at?: string;
    by?: string;
}

export interface BusQuestion {
    id: string;
    /** remember — как в телефоне (запоминается связью); once — опасное действие, один раз. */
    kind: 'remember' | 'once';
    from: string;
    to: string;
    handle: string;
    level: BusLevel;
    grant: string;
    danger?: string;
    /** Опасное, но «да» на него насовсем (микрофон, что слышит комнату): лист не говорит «только если ждёте сейчас». */
    standing?: boolean;
    fromTitle: string;
    toTitle: string;
    what: string;
    root: string;
    at: string;
}

export interface BusModes {
    house: BusMode;
    own: Record<string, BusMode>;
}

export interface BusOptions {
    /** Вопросы словами через облако: приложения спрашивают друг друга словами, ответ может уйти облачной модели. */
    cloudAsks: boolean;
}

/** Слово владельца об опасном умении: `target` — `app/radio:play` или `app/radio:*`; «всегда можно» для `caller`
 *  (`*` — для всех) или снятая/поставленная метка (`none` или имя опасности). */
export interface BusDangerWord {
    target: string;
    caller?: string;
    always?: boolean;
    mark?: string | null;
}

export interface BusOverview {
    participants: BusParticipant[];
    links: BusLink[];
    modes: BusModes;
    options: BusOptions;
    dangers: BusDangerWord[];
    questions: BusQuestion[];
}

export interface BusVisible extends BusParticipant {
    /** Умения, что видит этот участник: проходит ли сейчас и спросит ли сначала человека. */
    handles: Array<BusHandle & { allowed: boolean; asks: boolean }>;
}

export interface BusAppView {
    participant: BusParticipant;
    handles: BusHandle[];
    mode: BusMode;
    ownMode?: BusMode | null;
    links: BusLink[];
    reaches: BusVisible[];
    asked: string[];
    questions: BusQuestion[];
}

export interface BusJournalLine {
    seq: number;
    at: string;
    trail: number;
    root: string;
    kind: string;
    from: string;
    to: string;
    handle: string;
    outcome: string;
    ms: number;
    note?: string | null;
}

/** Черновик мастерской (DATA_DIR/packages-dev/<id>). */
/** Шаг работы агента мастерской (gateway/src/plugins/workshop/activity.rs; docs/plans/desk.md, «Делаю виджет»). */
export type AgentStepKind = 'asked' | 'added' | 'said' | 'tool' | 'result' | 'done' | 'failed' | 'stopped';

export interface AgentStep {
    /** Растёт по всем черновикам: `after` в чтении отдаёт только новее. */
    seq: number;
    /** Мс от эпохи. */
    at: number;
    /** asked — что попросили (с него начинается работа), added — что добавили по ходу («вдогонку»), said — что сказал агент, tool — вызов (о чём он: файл, фраза), result — его ответ; done/failed/stopped — конец. */
    kind: AgentStepKind;
    text: string;
    /** У tool и result — имя инструмента: write_file, read_file, check, try_phrase… */
    tool?: string;
    /** У result — seq его вызова (шага tool): вызовы одного хода идут разом, и ответ находит свой вызов по нему. */
    call?: number;
    failed?: boolean;
}

/** Куда можно отправить файл (capabilities/publish.rs): шлюз отправит сам (`direct`) или откроется страница площадки (`manual`). */
export interface PublisherCard {
    id: string;
    title: string;
    kind: 'direct' | 'manual';
    /** `video`, `image`, `text`. */
    accepts: string[];
    ready: boolean;
    needs?: string;
    /** `any` — везде, `pc` — только шлюз на компьютере. */
    runs: string;
    /** Чьи файлы берёт: `any` или `apps` — только ролики приложений (страница «смотри и выбирай»). */
    from: 'any' | 'apps';
    url?: string;
    about: string;
}

/** Поставщик голосов (capabilities/voices.rs): компьютер или облако. Ключа в ответе нет — только «задан · …a1b2». */
export interface VoiceProviderCard {
    id: string;
    title: string;
    ready: boolean;
    needs?: string;
    /** Текст уходит из дома к поставщику. */
    cloud: boolean;
    /** Тратит тариф владельца. */
    paid: boolean;
    /** Сам даёт время слов. */
    words: boolean;
    key?: { set: boolean; hint?: string };
    /** The key is Thinking's too: it is changed there. */
    keyShared?: boolean;
    about: string;
    problem?: string;
}

/** Проверка поставщика голосов: сколько голосов даёт ключ и что осталось на тарифе. */
export interface VoiceProviderCheck {
    voices: number;
    balance?: { used?: number; limit?: number; tier?: string; unit?: string } | null;
    problem?: string | null;
}

/**
 * Долгая задача приложения (gateway/src/tasks): что оно делает словами, ход в процентах и словах, чем кончилась.
 * `interrupted` — прервалась не по слову человека: шлюз перезапустился, приложение упало или замолчало.
 */
export interface AppTask {
    id: string;
    /** Чья: id приложения. */
    app: string;
    title: string;
    state: 'running' | 'done' | 'failed' | 'cancelled' | 'interrupted';
    /** 0–100; нет — приложение пока не знает. */
    percent?: number;
    text: string;
    result?: unknown;
    error?: string;
    /** «Отменить» нажато, приложение ещё не остановилось. */
    cancelRequested: boolean;
    /** Мс от эпохи, часы шлюза. */
    startedAt: number;
    updatedAt: number;
    endedAt?: number;
}

/** Задача с журналом её шагов. */
export interface AppTaskLog extends AppTask {
    log: Array<{ at: number; percent?: number; text: string }>;
}

/** Работа агента, как её отдаёт шлюз: `now` — его часы (мс от эпохи); у помощника по ним считают время работы колонки. */
export interface AgentActivity {
    jobs: AgentJob[];
    now?: number;
}

/** Ход работы над черновиком: шаги после `after`; `now` — часы шлюза, как в AgentActivity. */
export interface AgentLog {
    job: AgentJob | null;
    steps: AgentStep[];
    now?: number;
}

/** Работа агента над черновиком, как её показывает плашка. */
export interface AgentJob {
    draft: string;
    /** Название из манифеста черновика, если есть. */
    title: string | null;
    /** voice — голосом у колонки, panel — в пульте (мастерская, «+» → «Новый виджет»). */
    by: 'voice' | 'panel';
    asked: string;
    /** Мс от эпохи. */
    since: number;
    busy: boolean;
    ended?: number;
    last?: AgentStep;
    /** Сказанное по ходу этого запуска и когда агент его прочёл. */
    notes?: Array<{ text: string; at: number; read?: number }>;
}

/** Стол человека, как его хранит шлюз. */
export interface KeptDesk<T> {
    layout: T | null;
    /** ISO-время записи; null — ничего не хранится. */
    at: string | null;
}

/**
 * Why a desk is written (docs/plans/widgets-apps.md, stage 2): the gateway writes the event `desk.change` for a hand
 * move of these widgets, for «Расставить заново» and for «Вернуть как было». Other changes it finds itself.
 */
export interface DeskWhy {
    /**
     * `move` and `size`: changed by hand, these widgets; `grid`: the old canvas put on the grid, once
     * (docs/plans/desk-widgets.md); `reset`: «Расставить заново»; `restore`: «Вернуть как было».
     */
    kind: 'move' | 'size' | 'grid' | 'reset' | 'restore';
    widgets?: string[];
}

/**
 * An agent's card pinned on a desk (docs/plans/widgets-apps.md, §9): the parts of its `show_card`, kept by the gateway
 * under its own id. The desk draws it under the key `pinned.<id>`; the agent may update it by that id (`card_update`).
 */
export interface PinnedCardView {
    id: string;
    /** The agent that showed it: a work system's id. */
    agent: string;
    title?: string;
    card: Record<string, unknown>;
    at: string;
}

/** «Поставить на стол» under an agent's card: on the person's desk or on a project's. */
export interface PinCardInput {
    card: Record<string, unknown>;
    title?: string;
    agent: string;
    desk: 'gateway' | `project:${string}`;
    /** Where it was shown: the work's id. */
    from?: string;
}

/** The gateway takes at most this many widget keys in one `why=move`. */
const DESK_WHY_WIDGETS = 20;

/** The address of a desk: `gateway`, `helper` or `project:<thread>`, with why it is written. */
export function deskPath(key: DeskKey, why?: DeskWhy | null): string {
    const path = `/api/v1/desk/${encodeURIComponent(key)}`;
    if (!why) return path;
    const query = new URLSearchParams({ why: why.kind });
    const widgets = why.kind === 'move' || why.kind === 'size' ? (why.widgets ?? []).slice(0, DESK_WHY_WIDGETS) : [];
    if (widgets.length) query.set('widget', widgets.join(','));
    return `${path}?${query}`;
}

/**
 * «Что ушло из дома» (GET /api/v1/router/places): who answered this month, home, own cloud or cloud, as calls and
 * percents. `money` only for an admin, and only when the home has a cloud model to compare with.
 */
export interface RouterPlaces {
    from: number;
    to: number;
    thread: string | null;
    total: number;
    places: Array<{ place: 'home' | 'mine' | 'cloud'; calls: number; percent: number }>;
    money: {
        spentUsdMicro: number;
        unpriced: number;
        compare: { provider: string; model: string; title: string };
        /** null: the compare model has no known price. */
        savedUsdMicro: number | null;
    } | null;
}

export interface DraftView {
    id: string;
    kind?: PackageKind | null;
    title?: string | null;
    version?: string | null;
    files: Array<{ path: string; size: number }>;
    /** Манифест не читается — почему. */
    problems: string[];
    /** Что стоит на шлюзе под этим id и откуда. */
    installed?: string | null;
    origin?: PackageOrigin | null;
    /** Проба черновика на шлюзе идёт сейчас: какая версия, вместо какой и до какого времени. */
    trial?: DraftTrial | null;
    /** Кто просил, лицо, где он сейчас (docs/plans/voice-creation.md). */
    meta: DraftMeta;
    /** Настройки манифеста без значений: обычные и личные. */
    needs: DraftNeed[];
    /** «Готово: виджет «…». Ему нужен ключ Todoist. Примерите — или сразу на стол?» — собирает шлюз из манифеста. */
    readyLine?: string | null;
    /** Made in a project's chat: the project (`t-…`), whose desk it lands on. */
    project?: string | null;
}

/** Лицо черновика для людей: виджет на столе, навык (фразы колонке), игра, тема. */
export type DraftFace = 'widget' | 'skill' | 'game' | 'theme';

/**
 * Где черновик: агент работает → на примерке → на столе | в черновиках; или не вышло, или остановлен; не доделано (проверка
 * шлюза не прошла или запуск упёрся в предел); прервано (шлюз перезапустился, пока агент работал).
 */
export type DraftStage = 'working' | 'ready' | 'installed' | 'parked' | 'failed' | 'stopped' | 'unfinished' | 'interrupted';

/** Карточка черновика: её держит шлюз (packages-dev/.meta/<id>.json); у старых черновиков — прочитанная из того, что известно. */
export interface DraftMeta {
    /** panel — попросили в пульте, voice — у колонки. */
    by: 'panel' | 'voice';
    /** Кто вошёл в пульт или какая колонка просила (её тег). */
    who?: string | null;
    asked: string;
    kind: DraftFace;
    stage: DraftStage;
    /** Мс от эпохи. */
    updated: number;
    /** Последние слова агента: что он решил сам или его вопрос. */
    note?: string | null;
    /** false — карточку прочли из того, что известно (черновик старше карточек). */
    kept: boolean;
    /** Работа разговора, которой этот запуск принадлежит. */
    work?: string | null;
    /** Последний запуск ничего не поменял (`unfinished`): «ничего не поменялось», а не «готово». */
    unchanged?: boolean;
    /** The last run ended because the model's thinking took its whole answer again: «не доделано», and why. */
    overthought?: boolean;
}

/** Что начал `make`: черновик, его лицо и название на сейчас (агент может переименовать). */
export interface MadeDraft {
    draft: string;
    kind: DraftFace;
    title: string;
    /** Агент уже работал над черновиком: слова ушли в эту работу («вдогонку»), нового запуска нет. */
    noted?: boolean;
    /** «Сам или агенту» включено: черновик не начат, задача ушла агенту дома. Строка для показа: «Передаю агенту.» */
    handed?: string;
}

/** Как запустить черновик в песочнице: на примере (без сети) и с обычными настройками поверх значений по умолчанию. */
export interface DraftTrying {
    example?: boolean;
    settings?: Record<string, unknown>;
}

/** Что черновику нужно: обычное можно сказать, личное (secret) — только руками; личное без значения по умолчанию обязательно. */
export interface DraftNeed {
    key: string;
    title: string;
    type: 'string' | 'number' | 'boolean';
    description?: string | null;
    options?: string[] | null;
    default?: unknown;
    secret: boolean;
    required: boolean;
}

/** Проба на колонке: черновик работает на шлюзе до `until`, потом возвращается `previous` (или пакет уходит). */
export interface DraftTrial {
    version: string;
    previous?: string | null;
    wasEnabled: boolean;
    until: string;
}

/** Что сделает «Поставить» (GET …/install): версии, права и хосты, что даёт черновик. */
export interface InstallPlan {
    kind: PackageKind;
    title: string;
    from?: string | null;
    to: string;
    first: boolean;
    added: string[];
    removed: string[];
    hostsAdded: string[];
    hostsRemoved: string[];
    kept: string[];
    budget: { memoryMb: number; storageMb: number };
    phrases: string[];
    tools: string[];
    enabled: boolean;
    keptVersions: number;
}

/** Модель агента мастерской: свой выбор (null — умный профиль «Мозга») и кто отвечает сейчас. */
export interface WorkshopAgentModel {
    choice: BrainPick | null;
    answers: BrainProfile | null;
    smart: BrainProfile | null;
}

export interface WorkshopView {
    dir: string;
    drafts: DraftView[];
}

/** Строка журнала плагина: его console, вызовы, загрузки, что колонка сказала о его станциях. */
export interface JournalLine {
    at: string;
    level: string;
    message: string;
}

export interface CheckReport {
    ok: boolean;
    kind?: PackageKind | null;
    version?: string | null;
    manifest: string[];
    code?: string | null;
    exports: string[];
    missing: string[];
    warnings: string[];
    /** Чего не хватает в переводах (docs/plans/i18n.md): совет автору, не ошибка. */
    languages?: string[];
    /** The parts the draft's cards name and the kit does not have (docs/plans/widgets-apps.md, §1); `warnings` say it in words. */
    kitMissing?: Array<{ card: string; part: string }>;
    ms: number;
}

export interface RunReport {
    /** Запущено на примере черновика (examples.json): в сеть ничего не ушло. */
    example?: boolean;
    ok: boolean;
    result: unknown;
    error?: string | null;
    log: JournalLine[];
    said: string[];
    kv: Record<string, unknown>;
    ms: number;
}

export interface PhraseReport {
    /** Прогнано на примере черновика: в сеть ничего не ушло. */
    example?: boolean;
    text: string;
    normalized: string;
    matched?: string | null;
    handler?: string | null;
    capability?: string | null;
    slots: Record<string, unknown>;
    answer: unknown;
    speech?: string | null;
    play: Array<{ title: string; url: string; format: string; type: string }>;
    listen: boolean;
    letGo: boolean;
    error?: string | null;
    warnings: string[];
    log: JournalLine[];
    said: string[];
    ms: number;
}

/** Что администратор одобряет перед установкой: первую установку или новые права и хосты. */
export interface Approval {
    first: boolean;
    permissions: string[];
    hosts: string[];
    budget: { memoryMb: number; storageMb: number };
}

export interface InstallReport {
    installed: boolean;
    version?: string | null;
    needsApproval?: Approval | null;
    message: string;
    package?: PackageView | null;
}

/** Плагин в счёте памяти: сколько объявил и сколько держит сейчас. */
export interface PluginShare {
    id: string;
    title: string;
    enabled: boolean;
    loaded: boolean;
    budgetMb: number;
    actualMb?: number | null;
}

/** Когда срок у задачи расписания плагина (plugins/schedule.rs, When). */
export type ScheduleSpec =
    | { type: 'at'; at: string; days: 'daily' | 'weekdays' | 'weekends' | { on: number[] } }
    | { type: 'every'; minutes: number; from: string; to: string }
    | { type: 'once'; at_ms: number };

/** Ритм манифеста или задача из кода плагина, как их видит пульт. */
export interface ScheduleJob {
    id: string;
    title: string;
    source: 'manifest' | 'code';
    spec: ScheduleSpec;
    say?: string | null;
    handler?: string | null;
    /** Следующий срок — время колонки с её поясом (ISO). */
    next?: string | null;
    paused: boolean;
    problem?: string | null;
    last?: { atMs: number; outcome: string } | null;
}

/** Расписание плагина (GET /api/v1/packages/<id>/schedule). */
export interface ScheduleView {
    on: boolean;
    jobs: ScheduleJob[];
}

/** Картинки плагина (plugins/files.rs): что лежит, сколько занимает, предел здесь (на колонке — 5 МБ на все). */
/** Клавиатура MIDI у шлюза (docs/plans/midi.md): её вход и выход. */
export interface MidiDevice {
    name: string;
    input?: string;
    output?: string;
}

/** `GET /api/v1/midi`: есть ли MIDI здесь, клавиатуры и кто их слушает. */
export interface MidiView {
    available: boolean;
    why?: string;
    devices: MidiDevice[];
    listeners: Array<{ package: string; zone: 'local' | 'home' | 'remote'; devices: string[] }>;
}

/** Дорожки файла `.mid` (`POST /api/v1/midi/read`): мелодия — `[нота, начало, длина]` в долях. */
export interface MidiSongView {
    tempo: number;
    meter: [number, number];
    tracks: Array<{ index: number; name?: string; drums: boolean; notes: number; melody: Array<[number, number, number]> }>;
}

export interface PluginFilesView {
    files: Array<{ name: string; size: number; type: string; written: number }>;
    bytes: number;
    limitBytes: number;
    onStation: boolean;
}

/** История приложения (docs/plans/package-history.md): каждый шаг черновика и каждая версия, по хешу. */
export type HistoryKind = 'step' | 'install' | 'restore' | 'merge' | 'catalog' | 'copy' | 'found' | 'data' | 'removed';
export type HistoryWho = 'agent' | 'hand' | 'voice' | 'mcp' | 'catalog' | 'system';
/** Что вернуть: код, данные или всё вместе. */
export type RestoreWhat = 'code' | 'data' | 'code+data';

/** Запись истории: шаг, установка, возврат, объединение… */
export interface HistoryRecord {
    id: string;
    short: string;
    app: string;
    tree: string;
    parents?: string[];
    at: string;
    kind: HistoryKind;
    by: { who: HistoryWho; name?: string; via?: string };
    asked?: string;
    note?: string;
    version?: string;
    check?: string;
    /** Снимок данных плагина перед этой переменой. */
    data?: string;
    from?: string;
    what?: RestoreWhat;
    trial?: boolean;
    /** Где сделано: station, computer. */
    on?: string;
    /** Метки на записи: draft — черновик, installed — работает, catalog — из каталога. */
    marks: string[];
    /** Запись — прошлое черновика: объединять нечего, можно «взять из неё». */
    inDraft: boolean;
}

/** У своей копии: новая версия приложения, из которого она сделана. */
export interface HistoryUpstream {
    app: string;
    title?: string | null;
    record?: string | null;
    version?: string | null;
}

export interface HistoryFeed {
    app: string;
    records: HistoryRecord[];
    more: boolean;
    /** Старые записи убраны чисткой. */
    earlierGone: boolean;
    marks: Record<string, string>;
    upstream?: HistoryUpstream | null;
}

export interface HistoryFileChange {
    path: string;
    change: 'added' | 'removed' | 'changed';
    binary: boolean;
    /** op: « » — без изменений, «-» — убрано, «+» — добавлено, «…» — свёрнуто (text — сколько строк). */
    lines: { op: string; text: string }[];
}

export interface HistoryComparison {
    from?: string | null;
    to?: string | null;
    files: HistoryFileChange[];
    /** Перемены манифеста словами: версия, права, адреса, фразы. */
    manifest: string[];
}

export interface RestorePlan {
    app: string;
    record: HistoryRecord;
    what: RestoreWhat;
    current?: string | null;
    version?: string | null;
    canCode: boolean;
    dataFrom?: HistoryRecord | null;
    dataSummary?: string | null;
    rightsAdded: string[];
    hostsAdded: string[];
    needsApproval: boolean;
    dataVersionChanged: boolean;
    risky: boolean;
    lines: string[];
}

export interface RestoreReport {
    restored: boolean;
    needsApproval?: RestorePlan | null;
    message: string;
    record?: string | null;
    package?: PackageView | null;
}

export interface MergeState {
    app: string;
    base?: string | null;
    ours: string;
    theirs: string;
    conflicts: { path: string; why: string }[];
    reason: string;
    question?: { text: string; options: string[]; at: string } | null;
    asked?: string | null;
    started: string;
}

export interface MergeReport {
    state: 'merged' | 'agent' | 'nothing';
    message: string;
    record?: string | null;
    merge?: MergeState | null;
}

export type HistoryPlace = 'here' | 'home' | 'both';

/** Место истории и где она хранится — для «Памяти». */
export interface HistoryRoom {
    bytes: number;
    budgetBytes: number;
    policy: { place: HistoryPlace; budgetMb: number; days: number; steps: number; versions: number; data: number };
    onStation: boolean;
    apps: number;
    places: HistoryPlace[];
    home: boolean;
}

/** Картинки всех плагинов вместе — для «Ресурсы колонки». */
export interface PluginFilesSummary {
    bytes: number;
    limitBytes?: number | null;
    onStation: boolean;
}

/** Отложенная команда (skills/own/later_skill.rs): «через 10 минут выключи свет». `at` — мс с начала эпохи. */
export interface LaterCommandView {
    id: string;
    device: string;
    command: string;
    at: number;
}

/** A line of «Расписание» (clock/mod.rs, `TimerView`; docs/plans/always-on.md, section 13): who set it, when it runs
 * next, what it did last. */
export interface ClockTimerView {
    id: string;
    title: string;
    task: string;
    kind: 'once' | 'every' | 'watch';
    /** Who set it: `agent`, `thinking` (in a chat), `person` (a regular task), `app`, `device` (a station's delayed
     * command), `system`. */
    by: string;
    owner: string;
    key: string;
    /** The rhythm in words: «по будням в 07:30», «каждые 15 мин с 08:00 до 22:00», «один раз». */
    rhythm: string;
    nextAt: number | null;
    /** The next run on the home's clock: `2026-12-04 07:30`. */
    next: string | null;
    last: string | null;
    lastAt: number | null;
    /** The last run as a person's screen tells it; none: it has not run yet. `last` is its line of the log. */
    ran?: ClockRun;
    untilAt: number | null;
    enabled: boolean;
    failures: number;
    /** The chat it was set in, when that is a project. */
    thread?: string;
    /** May the caller switch it: only in the list of a project (`?thread=`). */
    mayChange?: boolean;
}

/**
 * What a run came to. `told`: the assistant did it itself, `words` are in the chat. `nothing`: nothing worth telling,
 * `words` say why. `task`: an agent took it, and the run is a task of the timer. `note`: it failed or did not come,
 * `words` are a sentence that says why.
 */
export interface ClockRun {
    at?: number;
    how: 'told' | 'nothing' | 'task' | 'note';
    words?: string;
}

/** A task offered and not yet taken («Утренняя сводка»): «Включить» writes it, on. */
export interface ClockOffer {
    id: string;
    title: string;
    task: string;
    rhythm: string;
}

/** «Расписание» as one list: the lines the caller sees, and the tasks offered to them. */
export interface ClockSchedule {
    timers: ClockTimerView[];
    offers: ClockOffer[];
}

/** Выключатель «Расписания плагинов»: включён ли и пускает ли его PLUGINS_SCHEDULES. */
export interface SchedulesSwitch {
    on: boolean;
    allowed: boolean;
}

/** Память и место плагинов (GET /api/v1/packages/resources): «Ресурсы колонки». */
export interface PackagesResources {
    placement: Placement;
    /**
     * На колонке бюджет соблюдается при загрузке: не помещается — сначала выгружаются простаивающие, иначе плагин не
     * загрузится. Включить можно всегда. На компьютере — только показ.
     */
    enforced: boolean;
    measured: boolean;
    totalMb: number;
    availableMb: number;
    reserveMb: number;
    gatewayMb?: number | null;
    pluginsMb: number;
    budgetMb: number;
    /** Занято сейчас загруженными плагинами (по их заявленным бюджетам). */
    committedMb: number;
    /** Можно загрузить ещё сейчас. */
    freeMb: number;
    /** Можно загрузить ещё, если выгрузить простаивающие. */
    roomMb?: number;
    /** Сколько плагинов загружено сейчас. */
    loaded?: number;
    pressure: 'normal' | 'warn' | 'critical';
    deferring: boolean;
    action: 'disable' | 'warn';
    disk: { freeMb?: number | null; reserveMb: number; packagesMb: number };
    plugins: PluginShare[];
    note: string;
}

export interface PackagesView {
    /** PLUGINS_DISABLED: пакеты видны, ни один плагин не работает. */
    safeMode: boolean;
    dir: string;
    placement: Placement;
    idleUnloadS: number;
    packages: PackageView[];
}

/** Что с пакетом каталога здесь: можно поставить, стоит, есть новее, не пойдёт, нужна подпись (плагины, этап 8). */
export type CatalogState = 'available' | 'installed' | 'update' | 'incompatible' | 'needsSignature';

/** Пакет из ленты каталога с его состоянием на этом шлюзе. */
/** Автор пакета сообщества, как его называет манифест: имя и, если есть, страница (только https). */
export interface PackageAuthor {
    name: string;
    url?: string | null;
}

export interface CatalogEntry {
    id: string;
    kind: PackageKind;
    version: string;
    title: string;
    description?: string | null;
    /** The languages it has texts in, its own first; none from an older gateway — Russian. */
    languages?: string[];
    /** The languages a character speaks as itself, its own first; none for other kinds and from an older gateway. */
    speaks?: string[];
    /** The word it wakes the home by: an activator app's, or a character's from its own package. None: an older gateway. */
    word?: string | null;
    /** The home's word app: it hears the characters' words too, in place of its own. */
    characterWords?: boolean;
    license?: string | null;
    /** Кто сделал пакет сообщества: имя и страница (https). У наших пакетов нет. */
    author?: PackageAuthor | null;
    verified?: boolean;
    runs?: string[];
    minGateway?: string | null;
    /** Что пакету понадобится: модель голоса, файл. */
    needs?: VoiceNeeds[] | null;
    /** Адреса шлюза: картинка и фразы-пробники, слышно до установки. */
    preview?: { image?: string | null; samples?: string[] } | null;
    /** Стоит ли: версия, что стоит (или true); нет — не стоит. */
    installed?: string | boolean | null;
    state: CatalogState;
    /** Почему нельзя поставить. */
    reason?: string | null;
    /** The DuoWave it needs to come in here, when only the hub's version is in the way. */
    needsGateway?: string;
    /** Кто выпускает пакет: издатель дополнительной ленты или поле самого пакета. */
    publisher?: string | null;
    /** Название дополнительной ленты, откуда пакет; у пакета главной ленты — нет. */
    source?: string | null;
    /** Пакет из своего источника, который добавили здесь по ссылке (шлюз 0.6 и новее). */
    own?: boolean;
    /** Движок кода (js, wasm, mcp, process, node) и права пакета — из ленты, до установки. */
    runtime?: string | null;
    permissions?: string[];
    /** Код из главной ленты, подписанной ключом каталога: «Подписано DuoWave». */
    signed?: boolean;
    // MagicPlace (docs/plans/magicplace.md; шлюз постарше этих полей не присылает).
    /** Лица приложения: виджет, навык, окно, расписание. */
    faces?: CatalogFace[];
    /** Где работает: в шлюзе, на компьютере, в сети; у персонажа и темы — нет. */
    place?: CatalogPlace | null;
    /** `prefer: home` в ленте: на колонке с Турбо работает у Турбо (docs/plans/home-and-devices.md, этап 5б). */
    preferHome?: boolean;
    /** У каждого в нём своё: ему говорят, кто из дома его открыл (`personal`, plugins/person.rs). */
    personal?: boolean;
    /** The services of «Подключения» it signs in to with the person's own account: `telegram`. */
    connects?: string[];
    /** Рекомендуем мы (только главная лента и наши). */
    recommended?: boolean;
    /** Когда появился в каталоге (ISO): ряд «Новое». */
    addedAt?: string | null;
    /** Название и описание на всех языках пакета — по ним ищет MagicPlace. */
    texts?: Array<{ lang: string; title: string; description?: string | null }>;
    /** Что скачает сам, кроме архива: Node шлюза, Remotion… — на языке пульта. */
    downloads?: CatalogDownload[];
    /** Новой версии поставленного нужен шлюз новее: его версия. */
    waits?: string | null;
    /** Поставленное приложение или плагин: включено ли — выключенному «Включить», а не «Открыть». */
    on?: boolean | null;
    /** Лента держит его скрытым (`unlisted`): в списке — только с «Показывать скрытые пакеты» или поставленный здесь. */
    unlisted?: boolean;
    /** Карточка агента: что поставить, как войти, его условия. */
    agent?: AgentCard;
    /** Пакеты-пара (`companions`): персонаж и его слово, позже — голос; ставишь один — предлагается другой. */
    companions?: Array<{ id: string; why?: string | null }>;
    /** Сколько займёт, до установки: ОЗУ по бюджету кода и память (файлы распакованными), МБ. */
    memoryMb?: number | null;
    sizeMb?: number | null;
    /** Стоит, включён и спит: не хватило ОЗУ, проснётся сам. */
    asleep?: boolean;
    /** What to say to it, as its manifest has it: shown before the install (docs/plans/app-windows.md, stage 8). */
    phrases?: string[];
    /** «Что нового» of this version, a sentence each, in the panel's language. */
    news?: string[];
    /** A set's list as its feed entry gives it (docs/plans/connections.md, §4): its skills, apps, «Работает с». */
    set?: CatalogSetList | null;
}

/** A set's list in the catalog's feed; the feed may add more fields. */
/** A skill of a set as the feed tells of it before it is added. */
export interface CatalogSkillText {
    name: string;
    description?: string;
    about?: string;
}

export interface CatalogSetList {
    /** Its skills by name; a feed may give a skill with its title and description. */
    skills?: Array<string | { name: string; title?: string; description?: string }>;
    /** What each skill is for, from its SKILL.md: a line, and the whole of it when the file gives it. */
    skillTexts?: CatalogSkillText[];
    /** The catalog ids of the apps it installs, each once. */
    apps?: string[];
    worksWith?: Array<{ category: McpCardCategory; cards: string[] }>;
    connectors?: Array<{ placeholder: string; category: string }>;
    servers?: SetServerOffer[];
    [more: string]: unknown;
}

/** Лицо приложения в ленте каталога. */
export type CatalogFace = 'widget' | 'skill' | 'window' | 'schedule';

/** Где работает приложение каталога: в шлюзе, на компьютере, в сети. */
export type CatalogPlace = 'gateway' | 'computer' | 'station' | 'network';

/** Что пакет скачает сам: что, около скольки МБ, когда (сразу или при первом использовании). */
export interface CatalogDownload {
    id: string;
    title: string;
    mb: number;
    when: 'install' | 'first-use';
}

/** Дополнительная лента каталога — её называет главная: чья, как называется, на связи ли. */
export interface CatalogSource {
    url: string;
    publisher: string;
    title: string;
    fetchedAt?: string | null;
    /** Не дозвались — её пакеты из последней копии (или их нет). */
    offline: boolean;
    problem?: string | null;
    /** Сколько её пакетов в каталоге. */
    count: number;
    /** Свой источник, добавленный здесь по ссылке (его можно убрать), а не лента, которую называет главная. */
    own?: boolean;
    /** Свой источник ответил 404 или 410: закрыт — его пакетов в каталоге нет, поставленные из него скрыты. */
    closed?: boolean;
}

/** Каталог пакетов (GET /api/v1/packages/catalog): лента с состоянием каждого; без сети — последняя копия. */
export interface CatalogView {
    /** Лента подписана ключом каталога: из неё ставятся и плагины. */
    signed?: boolean;
    /** У этой сборки есть ключ каталога. */
    keyed?: boolean;
    /** Есть адрес каталога (вшитый или PACKAGES_FEED_URL). */
    configured: boolean;
    /** Выключатель «Не загружать каталог» не стоит. */
    enabled: boolean;
    /** Скрытая возможность разработчика «Показывать скрытые пакеты» (настройка packages.show_hidden). */
    showHidden?: boolean;
    url?: string | null;
    fetchedAt?: string | null;
    /** Сети нет — показана последняя копия (или ничего). */
    offline: boolean;
    problem?: string | null;
    packages: CatalogEntry[];
    /** Дополнительные ленты, которые называет главная, по порядку, потом свои источники (шлюз постарше их не знает). */
    feeds?: CatalogSource[];
    /** Картинки и звуки ещё докачиваются: шлюз отдал список, не дождавшись их, — спросить снова чуть позже. */
    previewsComing?: boolean;
}

/** Голос персонажа: готов, нужна модель, ставится, не пойдёт здесь, говорит запасной или голоса нет вовсе. */
export interface CharacterVoice {
    state: VoiceState | 'fallback' | 'none';
    /** Модель, под которую снят голос персонажа здесь. */
    engine?: string | null;
    /** Карточка голоса в «Голосе». */
    cardId?: string | null;
    /** Запасной голос: им персонаж говорит, пока своего нет. `installed` — его файл здесь. */
    fallback?: { cardId: string; title: string; installed?: boolean } | null;
    needs?: VoiceNeeds | null;
    /** Ход установки модели, 0–100 (если шлюз его знает). */
    progress?: number;
    reason?: string | null;
    /** Дом говорит именно этим голосом. Хаб колонки не знает (скажет план её компьютера), хаб постарше не говорит. */
    speaks?: boolean;
    /** Каким голосом дом говорит вместо него, по названию. */
    instead?: string;
}

/** Регулятор тона: каждое положение подставляет в промт одну строку. */
export interface CharacterTone {
    id: string;
    title: string;
    /** Положение по умолчанию — номер в options. */
    default: number;
    options: Array<{ label: string }>;
}

/** Персонаж: встроенный характер или персонаж из пакета (`<пакет>:<персонаж>`). */
export interface CharacterView {
    id: string;
    title: string;
    description: string;
    badge?: string | null;
    builtin: boolean;
    package?: { id: string; version: string; license?: string | null; verified: boolean } | null;
    gender?: string | null;
    /** Цвет персонажа, #RRGGBB. */
    color?: string | null;
    /** Адрес аватара на шлюзе. */
    avatar?: string | null;
    samples: Array<{ text: string; url: string }>;
    tones: CharacterTone[];
    voice: CharacterVoice;
    /** Персонаж из пакета не разобрался: почему. */
    problem?: string | null;
    /** Чей голос, как говорит пакет: synthetic, consent или unknown — происхождение никто не проверял. */
    voiceOrigin?: string | null;
}

/** Кто говорит сейчас: id персонажа (null — свой текст), правили ли текст руками, есть ли в пакете новый. */
export interface ActiveCharacter {
    id: string | null;
    source?: string | null;
    edited: boolean;
    /** В пакете новый текст этого персонажа: true или сам текст (шлюз может прислать и его). */
    update?: boolean | string | { text?: string; version?: string } | null;
    /** Положения регуляторов: id тона → номер положения. */
    tones?: Record<string, number> | null;
}

export interface CharactersView {
    active: ActiveCharacter | null;
    characters: CharacterView[];
}

/**
 * The built-in character in the panel's language: the gateway has her card and regulators in Russian and English only,
 * and a home of another language read them in English. The ids and the positions are the gateway's.
 */
function inPanelWords(view: CharactersView): CharactersView {
    const words: Record<string, { title: string; options: string[] } | undefined> = tr.characters.builtInTones;
    return {
        ...view,
        characters: view.characters.map((character) =>
            character.builtin
                ? {
                      ...character,
                      title: tr.core.assistant,
                      description: tr.characters.builtInAbout,
                      tones: character.tones.map((tone) => {
                          const own = words[tone.id];
                          if (!own) return tone;
                          return { ...tone, title: own.title, options: tone.options.map((option, at) => ({ ...option, label: own.options[at] ?? option.label })) };
                      }),
                  }
                : character,
        ),
    };
}

/** Что выбрать вместе с персонажем: тоны, поставить ли модель голоса, «всё равно» при памяти впритык, менять ли голос. */
export interface ChooseInput {
    tones?: Record<string, number>;
    install?: boolean;
    anyway?: boolean;
    /** false — только характер, голос остаётся прежним. */
    voice?: boolean;
    /** false: the words stay as they are; without it the character's own word listens and the others go to rest. */
    word?: boolean;
}

/**
 * Ответ выбора: характер уже стоит; голос — готов, нужна модель (state: needs) или ждёт её (pending). `word` — его
 * слово, которое слушает теперь (прежнее отдыхает); null — слова у персонажа нет или его выключили сами.
 */
export interface ChooseResult {
    character?: CharacterView | string | null;
    word?: string | null;
    voice?: { state: string; needs?: VoiceNeeds | null; pending?: TtsPending | null } | null;
}

/** Человек дома: с паролем — входит в пульт; без — профиль, который знает колонка. */
export interface Person {
    id: string;
    name: string;
    role: Role;
    status: 'active' | 'disabled';
    canSignIn: boolean;
    restrictions: { allow?: string[]; deny?: string[] };
    profile: { color?: string; aliases?: string[] };
    lastLoginAt: string | null;
    createdAt: string;
}

/** Ответ входа: токен и кто вошёл. */
export interface SignedIn {
    token: string;
    user: PanelUser;
}

/** Вход снаружи: пароль верный, дальше код. */
export interface CodeNext {
    next: 'code';
    ticket: string;
}

/** Свои коды входа снаружи. */
export interface FactorView {
    on: boolean;
    recoveryLeft: number;
    since?: string;
}

/** Устройство, запомненное для входа снаружи. */
export interface RememberedDevice {
    id: string;
    name: string;
    createdAt: string;
    lastUsedAt?: string;
    /** Мс от эпохи: до какого времени пароль пускает без кода. */
    expiresAt: number;
}

/** «Внешний пульт»: включён ли, включены ли коды у того, кто смотрит, и у кого из людей они есть. */
export interface OutsideAccess {
    on: boolean;
    mine: boolean;
    people: Array<{ id: string; name: string; role: Role; codes: boolean }>;
}

/** Пересылка, через которую идёт внешний пульт (docs/plans/self-host-stage3.md, 2.1). */
export interface OutsideRelay {
    entry: string;
    name: string;
    details: { ready: boolean; names: string[]; pipes: number; window: number; links: number; why?: string };
    /** Связь с пересылкой есть. */
    up: boolean;
    /** Хаб ушёл «Только дома»: пересылка ничего не несёт. */
    keptOut: boolean;
    /** Внешний пульт идёт через неё сейчас. */
    carries: boolean;
}

/** «Подключить снаружи» на хабе (docs/plans/self-host-stage3.md, 2.7): имя снаружи, пути к хабу, ключ, пока он ждёт, и устройства, которые звонят хабу. */
export interface DialKey {
    /** Имя дома снаружи; нет, пока пересылка его не дала. */
    name?: string;
    /** Где телефон найдёт хаб напрямую (docs/plans/self-host-phone-spec.md, 10.3): сначала сеть дома, потом частная сеть. */
    paths?: DialPath[];
    /** Отпечаток ключа хаба снаружи, hex. */
    pin?: string;
    /** Одноразовый ключ, пока он ждёт устройство. */
    key?: string;
    /** Текст QR: `duowave://dial?host=…&lan=…&private=…&pin=…&key=…`, без имени или без адресов, когда их нет. */
    line?: string;
    until?: string;
    /** Для кого показан ключ, когда админ выбрал человека («Чей телефон»). */
    person?: DialPerson;
    /** Хаб на колонке: пересылки у него нет, телефон звонит ему только дома. */
    homeOnly?: boolean;
    devices: DialDevice[];
}

/** Человек дома, для которого ключ или от чьего имени работает устройство. Имени нет, когда его больше нет в доме. */
export interface DialPerson {
    id: string;
    name?: string;
}

/** Адрес прямого входа хаба: в сети дома или в частной сети (Tailscale, WireGuard и другие). */
export interface DialPath {
    kind: 'lan' | 'private';
    /** Адрес и порт: `192.168.1.20:7781`, `[fd12:3456::20]:7781`. */
    addr: string;
}

/** Устройство, которое звонит хабу: дома напрямую, по частной сети или через пересылку. */
export interface DialDevice {
    /** Его строка в «Устройствах». */
    id: string;
    name: string;
    device: 'mac' | 'phone' | 'other';
    ownHome: boolean;
    since: string;
    enabled: boolean;
    /** Его звонок на связи сейчас. */
    online: boolean;
    /** Даёт хабу что-то, как сказал в последний раз: Турбо. Иначе окно. */
    gives?: boolean;
    /** От чьего имени оно работает (телефон). Нет: каждый его запрос сам называет человека (Турбо). */
    person?: DialPerson;
    /** Как оно позвонило в последний раз, с запуска хаба. */
    via?: 'lan' | 'private' | 'relay';
}

/** Где звонок хабу сейчас: на связи, дома (хаб звонит сам), или почему связи нет. */
export type DialState = 'calling' | 'up' | 'home' | 'away' | 'late' | 'busy' | 'foreign' | 'version' | 'refused';

/** Хаб, которому этот компьютер звонит снаружи. */
export interface DialHub {
    /** Его строка в «Помогаю» (`link:…`). */
    id: string;
    home: string;
    hub: string;
    host: string;
    since: string;
    /** «Помогать хабу» включено. */
    helps: boolean;
    state: DialState;
}

/** Роли, права и возможности: из чего выбирают редакторы пульта. Источник — шлюз. */
export interface AccessCatalog {
    roles: Array<{ id: Role; title: string; description: string; grants: string[] }>;
    permissions: Array<{ id: string; title: string }>;
    capabilities: Array<{ id: string; title: string; permission: string }>;
}

export interface Me {
    id: string;
    kind: 'user' | 'apiKey' | 'household' | 'system';
    name: string;
    role?: Role;
    permissions: string[];
}

export interface ApiKey {
    id: string;
    name: string;
    grants: string[];
    createdAt: string;
    lastUsedAt: string | null;
    expiresAt: string | null;
    revoked: boolean;
}

/** Вариант модели: «Лайт 2 с часами» и цвета, в которых он продаётся (первый — по умолчанию). */
export interface LookVariant {
    id: string;
    title: string;
    /** Слово на сегменте выбора: «С часами». */
    label: string;
    clock: boolean;
    colors: string[];
}

/** Откуда часть вида: колонка сообщила сама, выбрал человек, или стоит по умолчанию. */
export type LookSource = 'station' | 'chosen' | 'default';

/** Вид колонки по решению шлюза: что ясно из её данных, что выбрал человек и что можно выбрать ещё. */
export interface StationLook {
    family: string;
    title: string;
    model: string;
    color: string;
    clock: boolean;
    modelFrom: LookSource;
    colorFrom: LookSource;
    /** Варианты, которые данные оставляют открытыми (один — решено). */
    variants: LookVariant[];
    /** Цвета варианта; один, если цвет колонка сообщила сама. */
    colors: string[];
    /** Наклейка-котик на фасаде: null — у модели наклеек не бывает (они есть только у Лайт 2); шлюз постарше не присылает. */
    sticker?: boolean | null;
}

export interface Station {
    device: string;
    name: string;
    status: 'approved' | 'pending' | 'blocked';
    lastAddress: string | null;
    firstSeen: string;
    lastSeen: string;
    /** Что колонка сказала о себе при синхронизации; шлюз постарше этих полей не присылает. */
    deviceModel?: string | null;
    deviceColor?: string | null;
    /** Прошивка, названная при последней синхронизации, и проверяли ли с ней шлюз (нет поля — о модели не знаем). */
    firmware?: string | null;
    firmwareTried?: boolean;
    /** Выбор человека; null — по умолчанию. */
    model?: string | null;
    color?: string | null;
    /** null — для этой модели рисунка нет. */
    look?: StationLook | null;
}

/** Работает · настроено (не проверено) · не настроено · выключено · скоро (нет в этой сборке) · нет связи. */
export type ConnectorState = 'ready' | 'configured' | 'unset' | 'off' | 'soon' | 'error';

export interface ConnectorView {
    manifest: {
        id: string;
        kind: string;
        title: string;
        description: string;
        cloud: boolean;
        env: string[];
        capabilities?: string[];
        /** Где настраивается: свой лист здесь, «Мозг», «Голос» или режим на дашборде. */
        setup?: 'panel' | 'brain' | 'voice' | 'mode';
    };
    status: { state: ConnectorState; detail?: string };
}

/** Итог «Проверить»: словами, у новостей — по каждой ленте. */
export interface ConnectorCheck {
    ok: boolean;
    text: string;
    at: string;
    items?: Array<{ key: string; ok: boolean; text: string }>;
}

/** Контакт подключения: имя и последние цифры номера (сам номер пульт не видит). */
export interface ContactView {
    name: string;
    hint: string;
}

export interface NewsFeedEntry {
    url: string;
    title?: string;
    topic?: string;
    catalog?: string;
    enabled: boolean;
}

/** Настройки подключения из «Коннекторов»: поля, маски секретов, откуда взялись, итог проверки. */
export interface ConnectorSettings {
    id: string;
    title: string;
    values: Record<string, unknown>;
    secrets: Record<string, { set: boolean; hint?: string }>;
    /** Настроено хоть раз (здесь или перенесено из .env). */
    stored: boolean;
    /** Всё ещё значения, перенесённые из .env. */
    fromEnv: boolean;
    /** Строки .env, которые шлюз больше не читает: их можно убрать. */
    envLeft: string[];
    status: ConnectorView['status'];
    check?: ConnectorCheck;
    /** Есть в этой сборке (звонков в сборке для колонки нет). */
    available: boolean;
    /** Сейчас идёт звонок через этот мост: сохранение его прервёт. */
    busy: boolean;
}

/** Кто написал боту и не в контактах: имя и последние цифры чата. */
export interface TelegramStranger {
    id: string;
    name: string;
    hint: string;
    at: string;
}

/** Вид своего агента: Hermes, OpenClaw или другой с адресом, как у OpenAI. */
export type AgentKind = 'hermes' | 'openclaw' | 'other' | 'simple';

/** «Всегда можно» агента, как его показывает окно: ключ, действие и чьё оно. */
export interface AlwaysShown {
    key: string;
    title: string;
    sub: string;
}

/** Подключённый агент (docs/plans/own-agent/first-version.md): по адресу и ключу, на этом компьютере или в облаке. */
export interface AgentLinkView {
    /** Id ключа DuoWave, сделанного для агента. */
    id: string;
    /** Его система работ, `agent-<id>`: поле `system` его работ. */
    system: string;
    /** «Hermes», «OpenClaw», «Другой агент»; встроенный агент — «Агент». */
    title: string;
    kind: AgentKind;
    /** Адрес агента: `http://127.0.0.1:8642` или `https://…`. */
    address: string;
    model: string;
    /** Как его называют голосом: «Гермес». */
    names: string[];
    /** Адрес на этом компьютере или в домашней сети. */
    home: boolean;
    createdAt: string;
    /** Встроенный агент DuoWave (машина на этом Mac): его зовут «Агент», что бы ни отвечало внутри. Шлюз постарше поля не знает. */
    own?: boolean;
    /** Инструменты, которые он зовёт без «Разрешить?»: ответ «Всегда можно». Шлюз постарше поля не знает. */
    always?: string[];
    /**
     * Они же словами их авторов: действие (`title`) и чьё оно (`sub`: приложение по его манифесту, сервер, DuoWave), по
     * ключу (`key`), которым их забывают. Шлюз постарше поля не знает: тогда строка — сам ключ.
     */
    alwaysShown?: AlwaysShown[];
    /** В «Кто берёт задачи» (docs/plans/agent-first.md, §4). Шлюз постарше поля не знает. */
    takes?: boolean;
}

/**
 * Агент в «Кто берёт задачи» (docs/plans/agent-first.md, §4), первый — первым: `box` — встроенный, `turbo` — на Турбо,
 * `linked` — подключённый по адресу, `simple` — простой агент, всегда последний. `computer` — у него есть компьютер.
 */
export interface ListedAgent {
    id: string;
    title: string;
    kind: 'box' | 'turbo' | 'linked' | 'simple';
    ready: boolean;
    computer: boolean;
}

/**
 * Скилл дома для агентов (crates/duowave-apps/src/agent_skills.rs): `bundled` — из сборки, `catalog` — «Рецепты» из
 * каталога, `person` — свой, `agent` — написал агент (`by` — его система). Встроенные и из каталога выключают, свои и
 * агентов убирают.
 */
export interface SkillView {
    name: string;
    description: string;
    origin: 'bundled' | 'catalog' | 'person' | 'agent';
    by?: string;
    made?: string;
    on: boolean;
    /** The set that brought it: it goes with the set. */
    set?: string;
    /** A kind of answer the agent picks by itself while it is on: page, table, pdf, widget, window. */
    answer?: string;
    /** The talking assistant uses it too. */
    talk?: boolean;
}

/** A «Свой сервер» a set offers (a Claude plugin's `.mcp.json`, §5): an address or a program, never both. */
export interface SetServerOffer {
    name: string;
    url?: string;
    command?: string;
    args?: string[];
}

/**
 * A set of this home (docs/plans/connections.md, §4): skills for the agents, the apps it installs, the services it works
 * with. From the catalog, or a person's (a Claude plugin, §5).
 */
export interface SetView {
    id: string;
    version: string;
    title: string;
    description?: string;
    source: 'catalog' | 'person';
    /** Every skill of it on. */
    on: boolean;
    skills: Array<{ name: string; description: string; on: boolean }>;
    /** The apps it names: installed here, and whether this set installed it. */
    apps: Array<{ id: string; installed: boolean; brought: boolean }>;
    /** «Работает с»: each category with its cards, and the connections of this home in it. */
    /** `agents`: «Агенту можно» is on, so the set's skills are told of it. */
    worksWith: Array<{ category: McpCardCategory; cards: string[]; connected: Array<{ id: string; title: string; agents: boolean }> }>;
    /** «Свой сервер» offers; a program only on a computer. */
    servers?: SetServerOffer[];
    /** It brought an app or a connection: «Удалить набор и его приложения» is shown. */
    brought: boolean;
    /** Where a person's set came from. */
    imported?: {
        from: 'github' | 'zip' | 'folder';
        repo?: string;
        path?: string;
        commit?: string;
        plugin: string;
        notTaken: string[];
        key: string;
    };
}

/** A thing a set brought or names, in the removal window. */
export interface SetMemberLine {
    kind: 'app' | 'connection';
    id: string;
    title: string;
    /** Why it stays: there before the set, another set needs it (`by`), built in. */
    why?: 'before' | 'needed' | 'built_in';
    by?: string;
}

/** What «Удалить набор» and «Удалить набор и его приложения» take away and what stays; after the removal, what went. */
export interface SetRemoval {
    skills: string[];
    goes: SetMemberLine[];
    stays: SetMemberLine[];
}

/** A Claude plugin in: the set made of it, or a marketplace's list to pick one from. */
export type SetImport =
    | { status: 'imported'; set: SetView; notTaken: string[]; commit?: string }
    | { status: 'choose'; plugins: Array<{ name: string; title: string; description?: string; link?: string }>; commit?: string };

/** An item of the outbox as «Журнал» shows it (docs/plans/always-on.md, section 13): what an agent, Thinking or an app
 * wanted to tell, and what was done with it. */
export interface OutboxLine {
    id: string;
    key: string;
    /** `agent-<key id>`, `thinking`, `app-<id>`, `work-<id>`, `telegram`, `system`. */
    source: string;
    person: string | null;
    device: string | null;
    why: 'asked' | 'question' | 'result' | 'news' | 'offer';
    urgency: 'now' | 'next_talk' | 'whenever';
    text: string;
    state: string;
    via: string | null;
    reason: string | null;
    reaction: string | null;
    deliverAt: number | null;
    sentAt: number | null;
    createdAt: number;
    /** What was done, in words: «Сказал», «Отложил», «Промолчал». */
    words: string;
    /** Why, in words: «Тихие часы», «Только когда прошу», «Уже говорил». */
    reasonWords: string | null;
}

/** How freely an agent speaks by itself: «Только когда прошу», «Когда важно» (the default), «Чаще». */
export type AgentFreedom = 'asked' | 'important' | 'more';

export interface OutboxSettings {
    judge: OutboxJudge;
    /** An agent's key id → its freedom. One not here has «Когда важно». */
    freedom: Record<string, AgentFreedom>;
    /** The home's quiet hours, minutes from midnight: nothing but answers is said aloud from `from` to `to`. */
    quiet: QuietHours;
    /** «Не беспокоить»: until when it holds, ms; null: off; none from an older gateway. */
    dndUntil?: number | null;
    /** None from an older gateway. */
    zone?: HomeZone;
}

/** The home's time zone: the one the person chose, else the hub's own (`own`; null: it knows none). */
export interface HomeZone {
    chosen: string | null;
    own: string | null;
}

/** Quiet hours in minutes from midnight; `from` after `to` goes over midnight (the default is 23:00 to 8:00). */
export interface QuietHours {
    from: number;
    to: number;
}

/** The judge (D8): `off` leaves rules A alone, `shadow` only writes, `careful` takes the sound away, `full` the item. */
export type OutboxJudge = 'off' | 'shadow' | 'careful' | 'full';

/** The judge in one language: its verdicts, what the outbox did, the quiet items pulled back. */
export interface JudgeNumbers {
    lang: string;
    judged: number;
    say: number;
    later: number;
    merge: number;
    quiet: number;
    none: number;
    said: number;
    held: number;
    merged: number;
    keptQuiet: number;
    dropped: number;
    pulledBack: number;
    /** Of the quiet and dropped ones; null when none was kept quiet. */
    pulledBackShare: number | null;
}

/** A model step of «Чутьё» in one language, for one kind of question. */
export interface SenseStepNumbers {
    /** `act` (Б9): what a phrase does to the works; `aim` — its old rows. */
    question: 'speak' | 'agent' | 'aim' | 'act';
    lang: string;
    by: 'small' | 'model';
    shadow: boolean;
    answers: number;
    medianMs: number | null;
    p95Ms: number | null;
    late: number;
    unsure: number;
    passed: number;
    /** The model was not reached, and an answer that does not read. A gateway before stage 0 sends neither. */
    failed?: number;
    unread?: number;
    compared: number;
    agreed: number;
}

/**
 * A model of «Чутьё» on one kind of question, on or in shadow (docs/plans/sense-decision-models.md, stage 0): how often
 * it was asked, answered, was unsure, failed, gave an answer that does not read, was late, and how long it takes.
 */
export interface SenseModelNumbers {
    /** `<provider>/<model>`. */
    model: string;
    question: 'agent' | 'act' | 'screen' | 'line' | 'speak';
    by: 'small' | 'model';
    shadow: boolean;
    asked: number;
    answered: number;
    stood: number;
    unsure: number;
    failed: number;
    unread: number;
    late: number;
    medianMs: number | null;
    p95Ms: number | null;
    /**
     * Beside an answer: its picks that would have stood, and those that were what was done. `corrected`: its picks that
     * were what was done and that the person undid afterwards. A gateway before stage А sends none of the three.
     */
    compared?: number;
    agreed?: number;
    corrected?: number;
}

/** Проверка малой модели «Чутья» на вопрос «сам или агенту» (docs/plans/agent-first.md, решение 14). */
export interface AgentFirstCheck {
    provider: string;
    model: string;
    lang: string;
    right: number;
    total: number;
    sureWrong: number;
    agentWrong: number;
    passed: boolean;
    ms: number;
    at: number;
    /** A decision model's only: its bar for the kind, one answer's time, how often each phrase was asked. */
    bar?: number;
    msMedian?: number;
    msP95?: number;
    times?: number;
}

/** A kind of question a decision model takes: who gets the phrase, a screen command, a phrase while tasks go. */
export type DeciderKindId = 'agent' | 'screen' | 'act';

/** One way a decision model is asked a kind: its mode that way, its last check asked that way, and its wait. */
export interface DeciderWay {
    mode: 'on' | 'shadow' | 'off';
    check: AgentFirstCheck | null;
    /** How long it is waited for, ms; none before its first check. */
    waitMs: number | null;
}

/**
 * A decision model on one kind: decides (`on`) or is only compared (`shadow`), and the check and the wait of the way
 * in use. It is asked a kind two ways, each with a check of its own: alone, and in one reading with the phrase's
 * other questions. A gateway before the readings sends neither `alone` nor `reading`.
 */
export interface DeciderKind extends DeciderWay {
    kind: DeciderKindId;
    alone?: DeciderWay;
    reading?: DeciderWay | null;
}

/** `GET /api/v1/agent-first/decider`: the decision model of «Чутьё», the row «Модель решений» of «Мозг». */
export interface DeciderView {
    model: BrainPick | null;
    /** Its checks run now. */
    checking: boolean;
    /** The home's language, the one it is checked in. */
    lang: string;
    kinds: DeciderKind[];
}

/** «Сам или агенту» (docs/plans/agent-first.md, этап 4): числа за 30 дней, малая модель. */
export interface AgentFirstView {
    numbers: {
        asked: number;
        picks: Record<string, number>;
        acted: Record<string, number>;
        outcomes: Record<string, number>;
        ms: Record<string, number>;
    };
    small: {
        provider: string;
        model: string;
        /** A decision model: its kinds go on by their own checks, it has no switch. */
        decides?: boolean;
        check: AgentFirstCheck | null;
        /** Фразы при задачах (docs/plans/continuous-talk-b.md, Б5): малая модель на `aim` и её проверка. */
        aim: { mode: SenseAimMode; check: AgentFirstCheck | null };
    } | null;
    /** Each model's own numbers for 30 days. A gateway before stage 0 of sense-decision-models sends none. */
    models?: SenseModelNumbers[];
    /** The decision model and its kinds; a gateway before stage А sends none. */
    decider?: DeciderView;
    /** The decision models tried beside the one in use, three at most. */
    candidates?: BrainPick[];
}

/** Малая модель на `aim`: выключена, в тени, решает. */
export type SenseAimMode = 'off' | 'shadow' | 'on';

/** `GET /api/v1/outbox/numbers`: the judge's numbers and «Чутьё»'s model steps since `from`. */
export interface SenseNumbers {
    from: number;
    speak: JudgeNumbers[];
    steps: SenseStepNumbers[];
}

/** What the export of the event log sends: `course` the shape of what happened (no texts, commands or paths), `texts` all of it. */
export type WorksExportLevel = 'course' | 'texts';

/** `GET /api/v1/works/export`: the event log's export as OpenTelemetry logs (src/works/export.rs). Off by default. */
export interface WorksExport {
    on: boolean;
    /** The OTLP/HTTP collector's address; `/v1/logs` is added when it is not there. */
    url: string;
    level: WorksExportLevel;
    /** When a batch last went (ms). */
    sentAt?: number;
    /** The last failure's words, until a batch goes again. */
    error?: string;
}

/** A watch rule over the events of works (src/works/watch): what it does, and whether it is on. */
export interface WatchRule {
    id: string;
    title: string;
    action: 'mark' | 'ask' | 'stop';
    severity: 'low' | 'medium' | 'high';
    on: boolean;
}

/** «Проверить ход»: the rules over a work's events so far. */
export interface WatchedWork {
    hits: Array<{ rule: string; title: string; action: WatchRule['action']; severity: WatchRule['severity']; event: number; at: number; kind: string; text?: string }>;
    events: number;
}

/** A budget of the router: dollars or tokens, its limit, its steps. */
export interface RouterBudget {
    measure: 'usd' | 'tokens';
    limit: number;
    steps: Array<{ at: number; do: 'cheaper' | 'ask' | 'stop' }>;
}

/** The general budgets: a work, an agent's day («Агент»), a watch's day («Слежка»). */
export interface RouterBudgets {
    works: RouterBudget;
    agent: RouterBudget;
    watch: RouterBudget;
}

/** What an agent spent today through DuoWave's model door, against «Агент». */
export interface AgentDay {
    key: string;
    spent: number;
    limit: number;
    measure: 'usd' | 'tokens';
    /** `cheaper` from 80%, `ask` at 100%: no turn till tomorrow. */
    step: 'cheaper' | 'ask' | 'stop' | null;
}

/** Итог проверки агента: что показать (`line`), а прошла — кто он и его модели. */
export interface AgentCheck {
    ok: boolean;
    /** «Hermes отвечает», «Ключ не подходит.», «По этому адресу никто не отвечает.» */
    line: string;
    kind?: AgentKind;
    title?: string;
    model?: string;
    models?: string[];
}

/** Что вставить в настройки агента дома: адрес домашней линии DuoWave и ключ к ней, показывается один раз. */
export interface AgentSnippet {
    /** Адрес домашней линии DuoWave для агента. */
    url: string;
    /** Ключ DuoWave: показывается один раз. */
    token: string;
    /** Готовые строки для config.yaml Hermes. */
    hermes: string;
    /** Готовые строки для настроек OpenClaw. */
    openclaw: string;
    /** Агенту на этом компьютере в контейнере: адрес DuoWave, как его видно из контейнера (там 127.0.0.1 — сам контейнер). */
    boxes?: AgentBoxUrl[];
}

/** Адрес домашней линии из контейнера: docker (host.docker.internal), docker-linux (мост Docker на Linux), wsl. */
export interface AgentBoxUrl {
    place: 'docker' | 'docker-linux' | 'wsl' | string;
    url: string;
}

/** Агент подключён: он сам, строка ответа («Hermes отвечает») и, агенту дома, строки для его настроек. */
export interface AgentConnected {
    link: AgentLinkView;
    line: string;
    snippet?: AgentSnippet;
}

/**
 * Где встроенный агент (docs/plans/own-agent/home-agent.md, этап 1): `unsupported` — не на этом компьютере (Windows,
 * Linux, шлюз без приложения для Mac), `off` — выключен, дальше — скачивание машины, её распаковка, запуск, работа,
 * остановка и сбой.
 */
export type OwnAgentPhase = 'unsupported' | 'off' | 'downloading' | 'unpacking' | 'starting' | 'running' | 'stopping' | 'failed';

/**
 * Одна из машин встроенного агента (crates/duowave-pc/src/own_agent/boxes.rs, docs/plans/own-agent/light-box-build.md):
 * `hermes` — Hermes, по умолчанию; `light` — лёгкий агент (FreeHand), только командами.
 */
export interface OwnAgentBox {
    id: 'hermes' | 'light' | string;
    /** Агент внутри: Hermes, FreeHand. */
    agent: string;
    version: string;
    /** Скачать, МБ; 0 — для этого Mac файла нет. */
    downloadMb: number;
    diskMb: number;
    ramMb: number;
    /** Уже на этом Mac: переход на неё ничего не скачивает. */
    downloaded: boolean;
    /** Есть файл: выпущена для этого Mac или собрана здесь. */
    available: boolean;
    /** Хорошо работает только с сильной облачной моделью. */
    needsStrongModel: boolean;
}

/**
 * Something the computer lacks before the agent's machine can run (crates/duowave-pc/src/own_agent/setup.rs): WSL and a
 * restart on Windows, the right to the virtualization on Linux.
 */
export interface OwnAgentStep {
    id: string;
    /** In the gateway's words. */
    text: string;
    /** The button that starts the system's own installer; none: the person does it themselves. */
    button?: string;
    /** A command to copy into a terminal. */
    command?: string;
    /** Its installer is at work. */
    running: boolean;
}

/** Встроенный агент: агент в своей машине с Linux, одно из подключений «Свой агент». */
export interface OwnAgentStatus {
    /** Здесь он может работать и ничего готовить не надо. */
    supported: boolean;
    /** Почему здесь нет, словами шлюза. */
    whyNot?: string;
    /** What to do once before it can run, in order; absent when nothing. */
    setup?: OwnAgentStep[];
    /**
     * What runs the machine: `vm` a Mac's own, `krun` Linux's (libkrun), `wslc` a WSL container on Windows, `container`
     * DuoWave on a server, `none`. An older gateway says nothing: a Mac.
     */
    machine?: 'vm' | 'krun' | 'wslc' | 'container' | 'none' | string;
    /** Человек включил его. */
    on: boolean;
    phase: OwnAgentPhase;
    /** Скачано или распаковано, байт, из `total`. */
    bytes: number;
    total: number;
    error?: string;
    /** Три сбоя за пять минут: ждёт «Повторить». */
    paused: boolean;
    /** Сколько займёт: память (диск) и ОЗУ, пока работает, МБ. */
    diskMb: number;
    ramMb: number;
    /** Id его подключения среди своих агентов (`GET /api/v1/agent-links`): в карточке он один раз, не в списке. */
    link?: string;
    /** Выбранная машина и версия агента в ней; шлюз постарше их не присылает (тогда это Hermes). */
    box?: string;
    version?: string;
    /** Все машины, для выбора. */
    boxes?: OwnAgentBox[];
}

/**
 * The built-in agent's machine now (`GET /api/v1/own-agent/machine`, docs/plans/one-interface.md, stage 10): its memory
 * and its own disk while it runs. A machine built before the `stats` word says neither.
 */
export interface OwnAgentMachine {
    running: boolean;
    memory?: { usedMb: number; totalMb: number };
    /** In GB, to a tenth. */
    disk?: { usedGb: number; totalGb: number };
}

/** Which log of the agent's machine: the sites it opened or was refused (a JSON line each), or its console. */
export type OwnAgentLogKind = 'net' | 'console';

/** One right of the built-in agent: «Разрешать · Спрашивать · Никогда». */
export type AgentRight = 'allow' | 'ask' | 'never';

/**
 * «Что ему можно» (`GET|PUT /api/v1/own-agent/rights`, stage 10). The defaults are what the agent did before the
 * choice: sites `allow`, commands `ask`, purchases `ask`, homeNetwork `never`. Sites and the home network apply at
 * the next connection of the machine; commands and purchases at Hermes's next approval (`never` refuses it without
 * asking, `allow` for both allows it). `hosts` — the sites the person allowed while sites or the home network ask;
 * `asked` — the ones refused while asking, the newest first, for «Разрешить».
 */
export interface OwnAgentRights {
    sites: AgentRight;
    commands: AgentRight;
    purchases: AgentRight;
    homeNetwork: AgentRight;
    hosts: string[];
    asked: string[];
    /** У выбранной машины нет вопросов о командах (лёгкий агент): строка команд — «Разрешать», не меняется. */
    commandsFixed?: boolean;
}

/** A part of the rights to change; `hosts` replaces the whole list. */
export type OwnAgentRightsChange = Partial<Pick<OwnAgentRights, 'sites' | 'commands' | 'purchases' | 'homeNetwork' | 'hosts'>>;

export interface NewsTopic {
    id: string;
    title: string;
    words: string[];
}

export interface CatalogFeed {
    id: string;
    title: string;
    site: string;
    url: string;
    topic: string;
}

export interface NewsCatalog {
    topics: NewsTopic[];
    feeds: CatalogFeed[];
}

export interface FeedPreview {
    url: string;
    title?: string;
    headlines: string[];
    count: number;
}

export interface AuditEntry {
    id: number;
    at: string;
    action: string;
    actor: { kind: string | null; id: string | null; name: string | null } | null;
    details: Record<string, unknown>;
}

/** Колонка, которую шлюз нашёл в сети (mDNS), — с её SSH, если он открыт. */
/** Колонка ждёт шлюз по прежнему адресу (was), а шлюз теперь на now: «Переподключить». */
export interface MovedGateway {
    address: string;
    device?: string;
    was: string;
    now: string;
}

export interface FoundStation {
    address: string;
    name?: string;
    txt: Record<string, string>;
    /** Программа SSH (`dropbear_2022.83`) или null: SSH закрыт. */
    ssh?: string | null;
}

export interface VoiceAddresses {
    url: string;
    quic: string;
}

/**
 * Чужое на колонке: id известного мода (yajavis, pulsar, quasar-bridge…) или след неизвестного — maind-off,
 * config-mount, alice-mount, alice-preload, low-memory. blocks — с ним DuoWave не заработает; warns — заработает, но
 * они могут мешать друг другу. detail — файл, библиотека или свободные мегабайты.
 */
export interface StationNeighbour {
    id: string;
    severity: 'blocks' | 'warns';
    detail?: string;
    /** Выключен своим же выключателем, но стоит: больше не мешает. */
    off?: boolean;
    /** Команда самого мода, которой его выключит «Выключить»; нет — кнопки нет. */
    switch?: string;
}

/** Первый взгляд на колонку — только чтение. */
export interface StationCheck {
    address: string;
    ssh: string | null;
    fingerprint?: string;
    facts?: { addresses: VoiceAddresses; deviceType?: string; softwareVersion?: string; pointsTo: 'yandex' | 'gateway' | 'other' };
    dataFreeKb?: number;
    arch?: string;
    client?: boolean;
    updates?: 'blocked' | 'on';
    /**
     * Наша копия quasar.cfg на колонке: mounted — подключена поверх файла прошивки; copy — есть, но при последней
     * загрузке не подключилась (refused: firmware-changed — прошивка сменила свой файл, то есть обновилась; gateway-off
     * — шлюз на колонке выключен); none — нет.
     */
    copy?: { copy: 'mounted' | 'copy' | 'none'; refused?: string; refusedAt?: number };
    /** Что ещё на колонке мешает DuoWave, худшее первым: шлюз только называет, ничего не удаляет. */
    neighbours?: StationNeighbour[];
    /** Свободная память колонки, КБ. */
    memAvailableKb?: number;
    device?: string;
    target?: VoiceAddresses;
    connected?: boolean;
    /**
     * no-ssh (порт закрыт), station-off (нет ответа), no-route (нет пути), ssh-slow / ssh-closed (порт открыт, но SSH
     * молчит или закрыл связь), no-connect, no-config, host-key-changed, auth-failed, unreachable — или текст ошибки.
     */
    problem?: string;
}

export type ConnectStepId = 'copy' | 'remove' | 'write' | 'verify' | 'reboot' | 'arrive';

/** Подключение или откат колонки: шаги, которые пульт показывает галочками. */
export interface ConnectJob {
    id: string;
    kind: 'connect' | 'restore' | 'uninstall';
    address: string;
    status: 'running' | 'done' | 'failed' | 'timeout';
    steps: Array<{ id: ConnectStepId; state: 'pending' | 'running' | 'done' | 'failed' | 'skipped' }>;
    copy?: string;
    device?: string;
    error?: string;
    startedAt: string;
}

/** Обновления шлюза (только у шлюза на Rust): что стоит, что предлагает лента выпусков и кто ставит обновление. */
/** Ход установки обновления: `done` и `total` в байтах, `total` — когда сервер назвал размер. */
export interface UpdateProgress {
    stage: 'download' | 'install' | 'restart';
    done: number;
    total?: number;
}

/** A release of the feed. */
export interface Release {
    version: string;
    notes?: string;
    date?: string;
    critical?: boolean;
}

export interface UpdateStatus {
    current: string;
    platform: string;
    /** Есть ли лента выпусков, которую шлюз проверяет. */
    feed: boolean;
    checkedAt?: string;
    /** critical — срочный выпуск: исправляет важное в этой версии (critical_below в ленте). */
    available: Release | null;
    /** The newest release of the feed, also while it is the one that runs here: what is new in it. */
    latest?: Release;
    installing: boolean;
    /** Как идёт установка: сколько скачано, потом установка и перезапуск. Не во время пробы на колонке (`trial`). */
    progress?: UpdateProgress;
    error?: string;
    /** The version that did not go in last; `error` says why. */
    failed?: string;
    /** desktop, docker, home-assistant: кто ставит обновления этого шлюза. */
    managedBy?: string;
    canInstall: boolean;
    /** Срочный выпуск шлюз ставит здесь сам, без кнопки (UPDATE_AUTO_CRITICAL; не в Docker и не в Home Assistant). */
    autoCritical?: boolean;
    /** Что сделать вместо «Обновить», если шлюз не ставит обновление сам. */
    hint?: string;
    /** На колонке: новая версия пробуется из памяти (gateway/src/updates/trial.rs). */
    trial?: UpdateTrial;
    /** На колонке, которую обновляет компьютер: «Поставить без компьютера» — только по кнопке (owner 20.11). */
    canInstallAlone?: boolean;
}

/**
 * Проба новой версии на колонке: `trying` — работает из памяти, прежняя на диске — путь назад; `waiting` — уже на диске,
 * ждёт тихой минуты для перезапуска; `stuck` — не записалась на диск (`message` — почему).
 */
export interface UpdateTrial {
    version: string;
    since: string;
    until: string;
    phase: 'trying' | 'waiting' | 'stuck';
    appsPaused: boolean;
    message?: string;
}

// ─── «Обновления» as one list (crates/duowave-home/src/updates/home, docs/plans/hub-and-devices.md, stage 6) ───

/**
 * `new`: something newer for it. `waits`: «Обновить всё» goes and its turn comes. `hand`: it is updated only where it
 * runs (`why`: what to do there). `unknown`: it does not answer.
 */
export type HomeUpdateState = 'fresh' | 'new' | 'waits' | 'going' | 'done' | 'failed' | 'asleep' | 'hand' | 'unknown';

/** `send`: its computer sends the new version to a speaker. */
export type HomeUpdateStage = 'download' | 'send' | 'install' | 'restart';

export interface HomeUpdateDevice {
    /** Its id in `GET /api/v1/home/devices`. */
    id: string;
    kind: 'computer' | 'speaker';
    name: string;
    os?: string;
    hub?: boolean;
    version?: string;
    /** The version it gets. */
    to?: string;
    /** The computer that gives a speaker its version, by its id here. */
    giver?: string;
    state: HomeUpdateState;
    /** A computer that sleeps gets it by itself at its return. */
    later?: boolean;
    stage?: HomeUpdateStage;
    percent?: number;
    why?: string;
    trial?: UpdateTrial;
}

/** `GET /api/v1/home/updates`: the devices that run DuoWave, in the order they are updated. */
export interface HomeUpdates {
    /** The version on offer; none — nothing newer for anyone. */
    version?: string;
    /** What is new in it; with nothing newer, in the version the home has. */
    notes?: string;
    date?: string;
    critical?: boolean;
    /** An urgent release goes in by itself. */
    auto?: boolean;
    feed: boolean;
    checkedAt?: string;
    error?: string;
    devices: HomeUpdateDevice[];
    /** «Обновить всё» goes: «1 из 2». */
    run?: { done: number; total: number };
    /** The speaker a computer updates: whether it does so by itself, and whether the speaker can do without it now. */
    speaker?: { id: string; auto?: boolean; alone: boolean };
}

// ─── Память персонажей (gateway/src/memory, docs/plans/memory.md) ───

/** Слой записи: дом — общий, личное — персонажа; из пакета — мир и знания персонажа (с мирами, этап 3). */
export type MemoryLayer = 'home' | 'personal';

/** Кто или что в графе дома. */
/** Что голос у колонки может поручать агенту: ничего, задачи без папки (по умолчанию) или всё, как администратор. */
export type AgentByVoice = 'no' | 'safe' | 'all';

/** Голос дома, пока говорящий не узнан: его роль, запреты и что он может поручать агенту (шлюз до 0.24 без `agent`). */
export interface HouseholdVoice {
    role: Role;
    restrictions: Person['restrictions'];
    agent?: AgentByVoice;
}

/** What a row of «Кто может разрешать» lets through: nothing, all but the most dangerous, all. */
export type YesAllows = 'none' | 'but_most' | 'all';

/** «Кто может разрешать» (docs/plans/dangerous-yes.md): a row for each place but the window at home, which always may. */
export interface YesFrom {
    phone: YesAllows;
    computer_voice: YesAllows;
    speaker: YesAllows;
    outside: YesAllows;
    /** «Ставить приложения голосом». */
    desk_by_voice: boolean;
    /** Whether this person may change it here: an admin, at home, in the window. */
    change: boolean;
}

export type MemoryEntityKind = 'household' | 'person' | 'pet' | 'room' | 'thing' | 'place' | 'org' | 'character';

/** Главный переключатель, «Запоминать мимоходом» и пауза. */
export interface MemoryState {
    enabled: boolean;
    inPassing: boolean;
    paused: boolean;
    /** До какого времени пауза; null при паузе — «пока не включу». */
    pausedUntil: string | null;
}

/** Кто сказал и где: задел на разделение памяти по людям дома. */
export interface MemoryOrigin {
    saidByKind: 'user' | 'household' | 'apiKey' | 'system' | 'contact';
    saidById: string | null;
    channel: 'station' | 'panel' | 'telegram' | 'api' | 'system';
    /** Колонка (её метка устройства), когда сказано у колонки. */
    station: string | null;
    /** Кто мог слышать: только сказавший или вся комната. */
    audience: 'speaker' | 'room';
    /** Персонаж, который услышал. */
    heardBy: string | null;
}

/** Факт с метками и именами, на которые он указывает. */
export interface MemoryFact {
    id: string;
    subjectId: string;
    relation: string | null;
    objectId: string | null;
    value: string | null;
    text: string;
    lang: string;
    /** `wish`: what the person wants of the home's helpers («Пожелания»), read at every background wake. */
    kind: 'fact' | 'opinion' | 'insight' | 'lesson' | 'todo' | 'wish';
    viewpoint: string | null;
    validFrom: string | null;
    /** Закрыт («больше не так», «забудь», заменён): с этого времени. */
    validTo: string | null;
    closedReason: string | null;
    replacedBy: string | null;
    confidence: number;
    importance: number;
    /** Всегда в подсказке. */
    pinned: boolean;
    mentions: number;
    source: 'voice' | 'model' | 'panel' | 'extract' | 'reflection' | 'package';
    episodeId: string | null;
    origin: MemoryOrigin;
    visibility: 'household' | 'person' | 'people' | 'character' | 'world';
    visibilityOwner: string | null;
    ownerId: string | null;
    /** A lesson's review (docs/plans/course-and-lessons.md, section 4); null for every other record. */
    review?: LessonReview | null;
    createdAt: string;
    updatedAt: string;
    subjectName: string;
    /** Кто или что это: у фактов о самом доме — household. */
    subjectKind: MemoryEntityKind | null;
    objectName: string | null;
    layer: MemoryLayer;
    /** How it is known: `guessed` (the model, the night) gets «Верно»; said by a person, given by a package. */
    how?: MemoryHow;
}

/** How a record is known (docs/plans/course-and-lessons.md, section 2). */
export type MemoryHow = 'said' | 'seen' | 'told' | 'guessed' | 'given';

/** Where a lesson stands: proposed waits for a person, approved is used, rejected never comes back. */
export type LessonReview = 'proposed' | 'approved' | 'rejected';

/** What a lesson is about. */
export type LessonKind = 'workflow' | 'correction' | 'gotcha' | 'convention' | 'debugging';

/** A lesson of a work folder (docs/plans/course-and-lessons.md, section 4). */
export interface Lesson {
    id: string;
    /** The work folder's id. */
    folder: string;
    folderName: string | null;
    text: string;
    kind: LessonKind;
    review: LessonReview;
    source: MemoryFact['source'];
    how: MemoryHow;
    pinned: boolean;
    importance: number;
    closed: boolean;
    closedReason: string | null;
    createdAt: string;
    updatedAt: string;
}

/** What «Уроки работ» did in a night. */
export interface WorkLessonsNight {
    /** The lessons it proposed or rewrote, as they stand now. */
    lessons: Lesson[];
    changes: MemoryChange[];
}

/** «Новое»: запись и строка журнала, которая её отменяет. */
export interface MemoryRecent extends MemoryFact {
    changeId: string | null;
}

/** Строка «пробуждения»: то, что всегда стоит в подсказке персонажа. */
export interface MemoryPromptItem {
    id: string;
    text: string;
    pinned: boolean;
    importance: number;
    mentions: number;
    updatedAt: string;
    layer: MemoryLayer;
    /** A guess nobody confirmed: the prompt says it as «похоже, …». */
    guessed?: boolean;
}

export interface MemoryOverview {
    state: MemoryState;
    counts: { home: number; personal: number; entities: number; episodes: number; closed: number };
    /** Сколько примерно занимает память и сколько ей можно. */
    bytes: number;
    limitBytes: number;
    recent: MemoryRecent[];
    /** «Глазами персонажа»: что всегда уходит в подсказку того, кто сейчас отвечает. */
    eyes: {
        character: { id: string; title: string; feminine: boolean };
        items: MemoryPromptItem[];
        tokens: number;
        maxTokens: number;
        maxItems: number;
    };
}

export interface MemoryEntity {
    id: string;
    kind: MemoryEntityKind;
    name: string;
    /** Другие имена: «Мария», «сестра Пети». */
    aliases: string[];
    accountId: string | null;
    contact: string | null;
    createdAt: string;
    updatedAt: string;
}

/** Строка списка «Дом»: сколько фактов и самый свежий. */
export interface MemoryEntityItem extends MemoryEntity {
    facts: number;
    note: string | null;
}

/** Связь «кто с кем»: факт, который соединяет двоих. */
export interface MemoryLink {
    factId: string;
    relation: string | null;
    otherId: string;
    otherName: string;
    otherKind: MemoryEntityKind;
    closed: boolean;
    text: string;
}

export interface MemoryEntityCard {
    entity: MemoryEntity;
    current: MemoryFact[];
    closed: MemoryFact[];
    links: MemoryLink[];
}

/** Строка журнала памяти: что сделано, кем и с чем; слова стёртого не хранятся. */
export interface MemoryChange {
    id: string;
    at: string;
    actorKind: string;
    actorId: string | null;
    action:
        | 'add'
        | 'edit'
        | 'close'
        | 'reopen'
        | 'erase'
        | 'pin'
        | 'unpin'
        | 'merge'
        | 'undo'
        | 'past'
        | 'date'
        | 'alias'
        | 'importance'
        | 'rollback'
        | 'confirm'
        | 'propose'
        | 'review';
    /** fact, entity; note — итог дня или дневник; run — ночь сна (её откат); lesson — урок рабочей папки. */
    target: 'fact' | 'entity' | 'note' | 'run' | 'lesson';
    targetId: string;
    summary: string;
    reason: string | null;
    /** Ночь сна, которая это сделала. */
    runId: string | null;
    undoneAt: string | null;
}

/** Модель, которой рефлексия думает ночью. */
export interface ReflectionModel {
    title: string;
    model: string;
    /** Вопросы уходят из дома. */
    cloud: boolean;
}

/** Модель памяти: своя дома (любая), как у «Мозга» или одна модель из «Мозга» — домашняя или облачная. */
export type MemoryModel = { mode: 'home' } | { mode: 'brain' } | { mode: 'pick'; provider: string; model: string };

/** Модель поставщика «Мозга» для выбора модели памяти. */
export interface ModelOption {
    provider: string;
    /** Поставщик для людей: «OpenAI», «Ollama». */
    title: string;
    model: string;
    cloud: boolean;
}

/** Рефлексия — часть сна: включена ли, её части; модель памяти, которой она думает. */
export interface ReflectionView {
    enabled: boolean;
    /** «Порядок»: склеить повторы, закрыть устаревшее, другие имена, даты, важность. */
    order: boolean;
    /** «Итог дня»: итог для дома и дневник персонажа. */
    day: boolean;
    /** Модель памяти, как выбрана. */
    model: MemoryModel;
    /** Модель, которая думает сейчас; null — память ждёт, `waiting` — почему. */
    using: ReflectionModel | null;
    waiting: string | null;
    /** Чем сейчас были бы «Своя, дома» и «Как у «Мозга»». */
    home: ReflectionModel | null;
    brain: ReflectionModel | null;
    /** Все модели поставщиков «Мозга», домашние первыми. */
    options: ModelOption[];
    /** Разговоров ждут рефлексии. */
    pending: number;
}

export type SleepPartState = 'done' | 'nothing' | 'waiting' | 'failed';

/** Что часть сна сказала о ночи. */
export interface SleepPartReport {
    part: string;
    title: string;
    state: SleepPartState;
    summary: string;
    lines: string[];
    at: string;
}

/** Ночь сна. */
export interface SleepRun {
    id: string;
    /** День, в который ночь началась, по часам колонки. */
    night: string;
    startedAt: string;
    finishedAt: string | null;
    trigger: 'schedule' | 'manual';
    state: 'running' | 'done' | 'partial' | 'nothing';
    parts: SleepPartReport[];
    attempts: number;
    rolledBackAt: string | null;
}

/** Итог дня для дома или запись в дневник персонажа. */
export interface SleepNote {
    id: string;
    kind: 'day' | 'diary' | 'week' | 'month';
    day: string;
    characterId: string | null;
    characterTitle: string | null;
    text: string;
}

/** Что рефлексия сделала за ночь. */
export interface ReflectionNight {
    changes: MemoryChange[];
    notes: SleepNote[];
    /** Сколько разговоров обдумано. */
    thought: number;
}

export interface SleepRunDetail extends SleepRun {
    details: { reflection?: ReflectionNight; work_lessons?: WorkLessonsNight; sense_lessons?: SenseLessonsNight };
}

// «Настройки → Чутьё» (stage 7 of docs/plans/agent-first-decisions.md): what the night's «Чутьё учится» found in what
// people corrected, waiting or in use.

/** Waiting for «Принять», or in use. */
export type SenseLessonState = 'proposed' | 'applied';

/** A phrase of this home and its right address, as a correction showed it. */
export interface SenseExample {
    id: string;
    /** «Чутьё»'s question «сам или агенту», or the open window's reader. */
    part: 'sense' | 'window';
    /** The phrase, cut to 120 characters. */
    said: string;
    /** «Чутьё»: self, new (a new task), work (goes on with the work it names); the window: take. */
    right: 'self' | 'new' | 'work' | 'take';
    /** What showed it: a task stopped at once, words moved, a task the face gave away, an agent asked for, the same
     * words said again with the wake word. */
    why: 'undone' | 'moved' | 'gave_away' | 'asked_agent' | 'again';
    /** When the phrase was said, ms. */
    at: number;
    night: string;
    state: SenseLessonState;
}

/** A threshold's move: `agent` (when the face gives a task to the agent), `small:<lang>`, `seat:<lang>`. */
export interface SenseMove {
    id: string;
    key: string;
    step: number;
    /** The value in use when it was found, and the one it made. */
    from: number;
    to: number;
    /** Wrong picks above the threshold, corrected «сама» answers just under it, decisions counted. */
    wrong: number;
    missed: number;
    decisions: number;
    night: string;
    state: SenseLessonState;
    /** The threshold in use now, and as it would be: with this move accepted, or with it removed. */
    now: number;
    then: number;
}

/** A threshold: the code's value, the tuned one (null: the code's is in use), its bounds. */
export interface SenseThreshold {
    key: string;
    code: number;
    tuned: number | null;
    min: number;
    max: number;
}

/** The last week from the event log. */
export interface SenseWeek {
    /** Where the words went, by who picked: sense, face, reader, rules. */
    picks: Record<string, number>;
    /** «Чутьё»'s answers on phrases, and the ones people corrected, by how. */
    decisions: number;
    corrections: Record<string, number>;
    /** Words moved by a correction. */
    moved: number;
    /** The face's «done» with no receipt behind it. */
    receipts: number;
    offers: { open: number; yes: number; no: number; expired: number };
    window: { taken: number; dropped: number; missed: number };
}

export interface SenseLessonsView {
    /** The night's part is on. */
    on: boolean;
    /** «Применять самой». */
    apply: boolean;
    /** Waiting and in use, the newest first. */
    examples: SenseExample[];
    moves: SenseMove[];
    thresholds: SenseThreshold[];
    week: SenseWeek;
}

/** A night's finding as it stands now: kept — waiting or in use; or how it went, from the event log: «Отклонить»,
 * «Убрать», «Вернуть как было» while in use, «Откатить ночь»; `gone` — otherwise (more were kept than fit). */
export type SenseNightState = SenseLessonState | 'rejected' | 'removed' | 'reset' | 'rolled_back' | 'gone';

/** What a night of «Чутьё учится» found, as it stands now. */
export interface SenseLessonsNight {
    items: Array<{
        id: string;
        what: 'example' | 'threshold';
        part?: 'sense' | 'window';
        said?: string;
        right?: SenseExample['right'];
        key?: string;
        from?: number;
        to?: number;
        state: SenseNightState;
    }>;
}

/** Сон: его час, идёт ли, части, последняя ночь. */
export interface SleepView {
    /** ЧЧ:ММ по часам колонки. */
    time: string;
    zone: string;
    next: string | null;
    running: string | null;
    /** Почему «Запустить сон сейчас» сейчас нечего делать; null — есть что. */
    whyNot: string | null;
    parts: Array<{ id: string; title: string; enabled: boolean; idle: string | null }>;
    last: SleepRun | null;
}

/** Пауза памяти: на час, до утра (по часам этого браузера) или пока не включат. */
export type MemoryPause = 'hour' | 'morning' | 'manual';

/** A window event after a character is chosen here: the face on top reads it again. */
export const CHARACTER_CHOSEN = 'duowave-character-chosen';

export const api = {
    health: () => get<Health>('/health'),
    /** «Как говорить с DuoWave»: микрофон компьютера запирает режим «Своё», колонка возвращает прежний. */
    /** Язык дома (docs/plans/i18n.md): его читает код приложений и пульт, где человек не выбрал свой. */
    language: () => get<HouseholdLanguage>('/api/v1/language'),
    setLanguage: (language: string) => put<HouseholdLanguage>('/api/v1/language', { language }),
    /** The home's language at the first setup: this device's choice, else what the home has (`homeLanguage`). */
    settleLanguage: async (): Promise<void> => {
        const { language: household, guessed } = await api.language();
        const wanted = homeLanguage(household);
        if (guessed || wanted !== household) await api.setLanguage(wanted);
    },
    /** «Выход в интернет» (docs/plans/own-server.md): кто ходит напрямую, кто через свой сервер. */
    egress: () => get<EgressView>('/api/v1/egress'),
    setEgress: (change: { on?: boolean; pick?: EgressPick; homeDirect?: boolean; onDownAll?: EgressOnDownAll; mode?: EgressMode; preferred?: string | null }) =>
        put<EgressView>('/api/v1/egress', change),
    setEgressRow: (id: string, change: { route?: string | null; onDown?: 'wait' | 'direct' | null }) =>
        put<EgressView>(`/api/v1/egress/rows/${encodeURIComponent(id)}`, change),
    resetEgressRows: () => del<EgressView>('/api/v1/egress/rows'),
    setEgressCustom: (hosts: string[]) => put<EgressView>('/api/v1/egress/custom', { hosts }),
    // «Сети дома» (docs/plans/self-host.md, decision 6): the networks whose devices count as home, the hub's addresses.
    homeNetworks: () => get<HomeNetworksView>('/api/v1/access/home-networks'),
    setHomeNetworks: (added: string[]) => put<HomeNetworksView>('/api/v1/access/home-networks', { added }),
    egressSeen: () => post<{ seen: boolean }>('/api/v1/egress/seen', {}),
    talkInput: () => get<VoiceInputSetting>('/api/v1/talk/input'),
    // Голос компьютера: ухо и голос приложения (этап 3 аудиоинтерфейса).
    talkVoice: () => ear<TalkVoiceView>('GET', '/api/v1/talk/voice'),
    setTalkVoice: (change: TalkVoiceChange) => ear<TalkVoiceView>('PUT', '/api/v1/talk/voice', change),
    voicePress: () => ear<{ state: VoiceView }>('POST', '/api/v1/talk/voice/press', {}),
    voiceRelease: (heldMs: number) => ear<{ state: VoiceView }>('POST', '/api/v1/talk/voice/release', { heldMs }),
    voiceStop: () => ear<{ state: VoiceView }>('POST', '/api/v1/talk/voice/stop', {}),
    /** The call of the chat's line on this computer: the voice channel's own talk session (simpler-hub.md, stage 1). */
    talkSessionStart: () => ear<{ state: VoiceView }>('POST', '/api/v1/talk/voice/session', {}),
    talkSessionEnd: () => ear<{ state: VoiceView }>('DELETE', '/api/v1/talk/voice/session'),
    talkSessionMute: (muted: boolean) => ear<{ state: VoiceView }>('PUT', '/api/v1/talk/voice/session', { muted }),
    /** «Стоп» в пилюле: голос замолкает, пилюля остаётся со словами. */
    voiceHush: () => ear<{ state: VoiceView }>('POST', '/api/v1/talk/voice/hush', {}),
    /** «Стоп» звенящего таймера компьютера в пилюле: сколько остановилось. */
    voiceTimersStop: () => ear<{ stopped: number }>('POST', '/api/v1/talk/voice/timers/stop', {}),
    voiceCheck: () => ear<{ ok: boolean; heard: string }>('POST', '/api/v1/talk/voice/check', {}),
    /** A short chime on the chosen output (the step «Доступы»): true once it played to the end. */
    voiceChime: () => ear<{ played: boolean }>('POST', '/api/v1/talk/voice/chime', {}),
    /**
     * Окно DuoWave из пилюли; с делом — в чате у его карточки («Показать»), с местом — там, где стоит окно инструмента
     * («Открыть»: `chat` или проект).
     */
    voicePanel: (to: { work?: string; place?: string } = {}) => ear<{ state: VoiceView }>('POST', '/api/v1/talk/voice/panel', to),
    /** Страница полосы поверх окон говорит приложению, какого размера пилюля и есть ли что показать. */
    voiceStrip: (fit: StripFit) => ear<StripFit>('POST', '/api/v1/talk/voice/strip', fit),
    /**
     * Какой вопрос сейчас виден на этом экране и весь ли он (docs/plans/dangerous-yes.md): согласие голосом на самое
     * опасное считается, только пока вопрос видно. Повторять каждые несколько секунд, `q: null` — больше не виден.
     */
    asksShown: (screen: string, q: string | null, whole: boolean) => ear<Record<string, never>>('POST', '/api/v1/talk/asks', { screen, q, whole }),
    setTalkInput: (input: VoiceInput) => put<VoiceInputSetting>('/api/v1/talk/input', { input }),
    // Колонка
    sessions: () => get<SessionSnapshot[]>('/api/v1/station/sessions'),
    unsupported: (limit = 30) => get<UnsupportedEntry[]>(`/api/v1/station/unsupported?limit=${limit}`),
    routes: () => get<RoutesSetting>('/api/v1/station/routes'),
    setRoutes: (routes: Record<string, string>) =>
        put<{ routes: Record<string, string>; problems: string[] }>('/api/v1/station/routes', { routes }),
    mode: () => get<ModeView>('/api/v1/station/mode'),
    setMode: (mode: PanelMode) => post<ModeView>('/api/v1/station/mode', { mode }),
    /** «Остаться»: режим, в который шлюз перешёл сам, становится выбором человека. */
    keepMode: () => post<ModeView>('/api/v1/station/mode/keep'),
    setYandexEar: (on: boolean) => post<ModeView>('/api/v1/station/mode/yandex-ear', { on }),
    availability: () => get<AvailabilityView>('/api/v1/availability'),
    placement: (station?: string, signal?: AbortSignal) => get<PlacementView>(forStation('/api/v1/placement', station), signal),
    startMove: (body: {
        to: MoveTo;
        /** Колонка, чей шлюз переносим: без адреса берётся её адрес. */
        station?: string;
        address?: string;
        gateway?: string;
        settingsHome?: 'station' | 'pc';
        remove?: boolean;
        /** «Заменить дом на колонке»: дом колонки уступает дому этого компьютера — её люди и персонажи пропадут. */
        replaceHome?: boolean;
    }) => post<MoveJob>('/api/v1/placement/move', body),
    moveJob: (id: string) => get<MoveJob>(`/api/v1/placement/move/${encodeURIComponent(id)}`),
    setSafety: (on: boolean, station?: string) => post<unknown>(forStation('/api/v1/placement/safety', station), { on }),
    setStationAutoUpdate: (on: boolean, station?: string) =>
        post<unknown>(forStation('/api/v1/placement/auto-update', station), { on }),
    updateStationGateway: (station?: string) =>
        post<StationUpdateStarted>(forStation('/api/v1/placement/update-station', station)),
    /** Из окна колонки (`?via=`): попросить компьютер, который её ведёт, обновить её шлюз — мимо прохода. `version` —
     *  что колонка увидела в ленте сама: компьютер не знает ничего новее — посмотрит в ленту снова. */
    updateStationFromComputer: (station: string, version?: string) =>
        ownCall<StationUpdateStarted>('POST', forStation('/api/v1/placement/update-station', station), version ? { version } : {}),
    /** Из окна колонки: что компьютер, который её ведёт, знает о ней (его размещение) — мимо прохода. */
    stationFromComputer: (station: string) => ownCall<PlacementView>('GET', forStation('/api/v1/placement', station)),
    inspectStation: (station?: string) =>
        post<{
            installed: boolean;
            running: boolean;
            disabled: boolean;
            /** Служба есть, а программы шлюза нет: свет выключили, пока обновление её записывало. */
            programMissing?: boolean;
            local: boolean;
            fired?: string | null;
            status?: Record<string, unknown> | null;
            log?: string;
            /** Кто и когда переключал голос колонки (voice.sh, voice/changes.log). */
            voiceChanges?: string;
        }>(forStation('/api/v1/placement/inspect', station)),
    retryStation: (station?: string) => post<unknown>(forStation('/api/v1/placement/retry', station)),
    stationVoice: (to: 'local' | 'yandex', station?: string) =>
        post<unknown>(forStation('/api/v1/placement/station-voice', station), { to }),
    /** Шлюз на колонке поставлен вручную: компьютер связывается с ним по адресу и ключу пары. */
    linkStation: (address: string, port: number, key: string) => post<StationGatewayView>('/api/v1/placement/link', { address, port, key }),
    /** Связать по паролю пульта колонки: компьютер берёт ключ пары у неё сам (docs/plans/desk.md, этап 4). */
    pairStation: (address: string, port: number, password: string, name?: string) =>
        post<StationGatewayView>('/api/v1/placement/pair-station', { address, port, password, name: name || undefined }),
    /**
     * «Связать заново» (issue #11): колонка, которую компьютер уже знает, не принимает его ключ пары. Компьютер входит в её
     * пульт по паролю и берёт новый ключ, запись о колонке остаётся. Всегда у этого компьютера, мимо прохода: и из окна
     * колонки, где обычные запросы идут ей самой.
     */
    relinkStation: (station: string, password: string, name?: string) =>
        ownCall<StationGatewayView>('POST', '/api/v1/placement/relink-station', { station, password, name: name || undefined }),
    /** «Дом уже есть»: компьютер просится в дом Турбо — центр говорит код (этапы 2–3 плана home-setup-flow). */
    /** `window`: a hub typed by its address (docs/plans/self-host.md, stage 1) pairs as a window only, «Помогать» off. */
    pairCode: (address: string, port?: number, kind?: 'turbo' | 'ear', window?: boolean) =>
        post<PairCodeAsked>('/api/v1/placement/pair-code', { address, port, kind, window }),
    pairCodeEnter: (id: string, code: string) =>
        post<StationGatewayView & { joined: boolean; helping: boolean }>(`/api/v1/placement/pair-code/${encodeURIComponent(id)}`, { code }),
    pairCodeLook: (id: string) => get<PairCodeLook>(`/api/v1/placement/pair-code/${encodeURIComponent(id)}`),
    pairCodeSay: (id: string) => post<{ said: boolean; told?: JoinTold }>(`/api/v1/placement/pair-code/${encodeURIComponent(id)}/say`),
    /** «Состояние дома» центра: строка на каждое, с действием, которое его чинит. */
    homeStatus: (signal?: AbortSignal) => get<HomeStatusView>('/api/v1/home/status', signal),
    /** Центр: кто просится в дом — с кодом; «Разрешить», «Это не я». */
    homeJoins: (signal?: AbortSignal) => get<HomeJoinRequest[]>('/api/v1/home/joins', signal),
    approveJoin: (id: string) => post<unknown>(`/api/v1/home/join/${encodeURIComponent(id)}/approve`),
    denyJoin: (id: string) => post<unknown>(`/api/v1/home/join/${encodeURIComponent(id)}/deny`),
    probeStation: (address: string, port?: number) =>
        get<{ gateway: boolean; id?: string | null; kind?: 'speaker' | 'computer' | null; name?: string | null; version?: string | null; port: number; earOf?: { address: string; port: number } | null; home?: { id: string } | null }>(
            `/api/v1/placement/probe?address=${encodeURIComponent(address)}${port ? `&port=${port}` : ''}`,
        ),
    /** Шлюз на колонке: голос колонки — Яндексу или обратно себе, без компьютера. */
    giveBack: () => post<unknown>('/api/v1/placement/give-back'),
    pointLocal: () => post<unknown>('/api/v1/placement/point-local'),
    homeServer: () => get<HomeServerStatus>('/api/v1/home-server'),
    setHomeServer: (url: string, key?: string) => put<HomeServerStatus>('/api/v1/home-server', { url, key }),
    removeHomeServer: () => del<HomeServerStatus>('/api/v1/home-server'),
    checkHomeServer: () => post<HomeServerStatus>('/api/v1/home-server/check'),
    /** Пульт колонки: адрес ПК, ключ, «ПК помогает колонке» — что не передано, остаётся. */
    linkHomeServer: (body: { url?: string; key?: string; enabled?: boolean }) => post<HomeServerStatus>('/api/v1/home-server/link', body),
    /** Пульт ПК: «ПК помогает колонке» — колонка опирается на этот ПК или работает одна. */
    setHelperParts: (without: HelperPart[], station?: string) => post<StationGatewayView>(forStation('/api/v1/placement/helper', station), { without }),
    helperServed: (signal?: AbortSignal) => get<HelperServed>('/api/v1/home-server/served', signal),
    /** «Не давать компьютеру спать» приложения DuoWave на компьютере; managed: false — пульт не в приложении. */
    desktopAwake: () => get<{ managed: boolean; keepAwake?: boolean }>('/api/v1/desktop/awake'),
    setDesktopAwake: (on: boolean) => put<{ managed: boolean; keepAwake: boolean }>('/api/v1/desktop/awake', { on }),
    /**
     * «Запускать при входе» of the DuoWave app (stage 10): its login item, the same the tray switches. managed: false —
     * the panel is not in the app; autostart absent — the system did not say. A gateway without the route answers 404.
     */
    desktopAutostart: () => get<{ managed: boolean; autostart?: boolean }>('/api/v1/desktop/autostart'),
    setDesktopAutostart: (on: boolean) => put<{ managed: boolean; autostart: boolean }>('/api/v1/desktop/autostart', { on }),
    setStationHelper: (on: boolean, station?: string) =>
        post<StationGatewayView>(forStation('/api/v1/placement/helper', station), { on }),
    // Помощники (docs/plans/home-and-helpers.md, блок 1): список, порядок, регулятор, «Где сейчас»; у компьютера — ключ
    // подключения и кому он помогает. Каждая перемена списка отвечает всем списком. Шлюз 0.11 отвечает 404.
    homeDevices: (signal?: AbortSignal) => get<HomeDevices>('/api/v1/home/devices', signal),
    machine: () => get<MachineView>('/api/v1/machine'),
    /** The end of the onboarding, finished or skipped (docs/plans/simpler-hub.md, stage 6e): the gateway writes `setup.done`. */
    setupDone: (body: { branch: string; outcome: 'finished' | 'skipped'; at?: string; lang: string; picks: Array<{ what: string; advised?: string; picked?: string }> }) =>
        post<unknown>('/api/v1/setup/done', body),
    homeRooms: (signal?: AbortSignal) => get<{ rooms: Record<string, HomeRoom> }>('/api/v1/rooms', signal),
    setHomeRoom: (device: string, change: Partial<Record<keyof HomeRoom, unknown>>) =>
        put<HomeRoom & { device: string }>(`/api/v1/rooms/${encodeURIComponent(device)}`, change),
    /** Второе устройство дома как ухо центра (этап 4): его центр, перейти в ухо, снова своим центром. */
    homeEar: (signal?: AbortSignal) => get<{ earOf: { address: string; port: number; name?: string; since: string } | null; copiedRevision?: number | null }>('/api/v1/home/ear', signal),
    setHomeEar: (centre: { address: string; port?: number; key: string; name?: string }) => put<unknown>('/api/v1/home/ear', centre),
    leaveHomeEar: () => del<unknown>('/api/v1/home/ear'),
    /** «Сделать центром»: у центра — эта колонка становится центром, а он — её ухом. */
    makeCentre: (device: string) => post<{ centre: { address: string; port: number } }>('/api/v1/home/centre', { device }),
    homeApps: (signal?: AbortSignal) => get<{ apps: HomeApp[]; places: HomeAppPlace[] }>('/api/v1/home/apps', signal),
    /** Что подключено к компьютерам дома — у центра (в окне колонки — через проход): по видам, у каждого места. */
    homePlugged: (signal?: AbortSignal) => get<PluggedView>('/api/v1/home/plugged', signal),
    /** Где дом делает дела вида отныне: `place` — '' (сам центр) или id Турбо; `name` — как его зовут. */
    choosePlugged: (kind: string, place: string) =>
        post<{ kind: string; place: string; name: string }>('/api/v1/home/plugged/choice', { kind, place }),
    /** Разбудить спящий компьютер по домашней сети: ответ — когда он на связи или через 20 с, что нет. */
    wakePlace: (place: string) => post<{ place: string; awake: boolean }>('/api/v1/home/plugged/wake', { place }),
    /** «Что этот компьютер даёт дому» — всегда у шлюза этого компьютера, мимо прохода. */
    pluggedShares: (signal?: AbortSignal) => ownCall<SharesView>('GET', '/api/v1/home/plugged/shares', undefined, signal),
    /** Все галочки разом: вид, которого нет в списке, вернётся к умолчанию. */
    setPluggedShares: (kinds: Record<string, boolean>) => ownCall<SharesView>('PUT', '/api/v1/home/plugged/shares', { kinds }),
    helpers: (signal?: AbortSignal) => get<HelpersView>('/api/v1/helpers', signal),
    /**
     * Что даёт помощник по этому адресу и ключу — до сохранения: ничего не записано, ключ подключения не потрачен.
     * `replace` — «Подключить заново»: та же проверка «уже в списке», что у сохранения, пропускает эту строку.
     * `matched` — строка списка, которую сохранение обновит на месте (её имя и «Не брать у него…» останутся): та, что
     * названа в `replace`, или помощник, уже стоящий в списке с тем же закреплённым сертификатом (этап 7).
     */
    probeHelper: (url: string, key: string, replace?: string) =>
        post<{ helper: HelperView; matched?: string }>('/api/v1/helpers', { url, key, dryRun: true, replace }),
    /** Весь список, `id` сохранённой строки и `matched`, когда обновлена строка, что уже была: `name` и `without` тогда не применены. */
    addHelper: (body: { url: string; key: string; name?: string; without?: Ability[]; replace?: string }) =>
        post<HelpersView & { id: string; matched?: string }>('/api/v1/helpers', body),
    updateHelper: (id: string, change: { name?: string; enabled?: boolean; without?: Ability[] }) =>
        put<HelpersView>(`/api/v1/helpers/${encodeURIComponent(id)}`, change),
    orderHelpers: (ids: string[]) => put<HelpersView>('/api/v1/helpers/order', { ids }),
    removeHelper: (id: string) => del<HelpersView>(`/api/v1/helpers/${encodeURIComponent(id)}`),
    checkHelper: (id: string) => post<HelpersView>(`/api/v1/helpers/${encodeURIComponent(id)}/check`),
    /**
     * A computer of the home led from its hub (docs/plans/hub-and-devices.md, stage 4): its models, voices and version, and
     * what waits for it while it sleeps. `whole`: every voice of the open registry too. An older hub answers 404.
     */
    computer: (id: string, ask: { whole?: boolean; only?: 'update' } = {}, signal?: AbortSignal) =>
        get<ComputerView>(`${computerPath(id)}${queryOf({ whole: ask.whole ? '1' : undefined, only: ask.only })}`, signal),
    /** «Сменить модель» there: a model that is not here comes down, the former one works till then. `take`: the work too. */
    setComputerHearing: (id: string, model: string, take = false) => put<ComputerTook>(`${computerPath(id)}/hearing`, { model, take }),
    /** «Сменить голос» there; what it lacks and tight memory are refused as by `activateTts`. */
    setComputerVoice: (id: string, choice: { modelId: string; voiceId?: string; install?: boolean; anyway?: boolean; take?: boolean }) =>
        put<ComputerTook>(`${computerPath(id)}/voice`, choice),
    /** Its own update from its own feed; `all`: then the speaker it gives its version to. */
    updateComputer: (id: string, what: 'self' | 'all' = 'self') => post<ComputerTook>(`${computerPath(id)}/update`, { what }),
    /** What waits for it is called off; with nothing waiting, a voice on its way there. */
    callOffComputer: (id: string, what: 'hearing' | 'voice' | 'update') => del<{ waits: ComputerWaits }>(`${computerPath(id)}/${what}`),
    setAway: (away: Away) => put<HelpersView>('/api/v1/helpers/away', { away }),
    /** Где хаб и его переезд (self-host 2.3–2.4). */
    hub: () => get<HubView>('/api/v1/home/hub'),
    setHubPlace: (place: HubPlace) => put<HubView>('/api/v1/home/hub/place', { place }),
    /** «Сделать хабом»: переезд на Турбо с этой записью. */
    moveHub: (helper: string) => post<HubView>('/api/v1/home/hub/move', { helper }),
    abortHubMove: () => post<HubView>('/api/v1/home/hub/move/abort'),
    stayHub: () => post<HubView>('/api/v1/home/hub/move/stay'),
    removeHubKept: () => post<HubView>('/api/v1/home/hub/kept/remove'),
    /** «Где работает» (stage 10): a device for one ability (an entry's id, `self` for this computer), null — the order. */
    chooseHelperDevice: (ability: ChosenAbility, device: string | null) =>
        put<HelpersView>('/api/v1/helpers/chosen', { ability, device }),
    /** Этот шлюз: его имя, имя по умолчанию и дано ли имя человеком. */
    gatewaySelf: () => get<GatewayView>('/api/v1/gateway/self'),
    /** Имя этого шлюза, как его видят помощники; null — имя по умолчанию. */
    renameGateway: (name: string | null) => put<GatewayView>('/api/v1/gateway/self', { name }),
    /** Ключ подключения этого компьютера — только администратору; открыть его — принимать ключ 15 минут. */
    helperKey: () => get<HelperKeyView>('/api/v1/helpers/key'),
    rotateHelperKey: () => post<HelperKeyView>('/api/v1/helpers/key/rotate'),
    setHelperOutside: (url: string | null) => put<HelperKeyView>('/api/v1/helpers/key/outside', { url }),
    helperClients: (signal?: AbortSignal) => get<{ clients: ClientView[] }>('/api/v1/helpers/clients', signal),
    setClientGives: (id: string, gives: Ability[]) => put<{ clients: ClientView[] }>(`/api/v1/helpers/clients/${encodeURIComponent(id)}`, { gives }),
    /** «Помогать хабу»: включено — хаб берёт то, что взял бы свой дом, выключено — ничего. */
    setClientHelping: (id: string, helping: boolean) => put<{ clients: ClientView[] }>(`/api/v1/helpers/clients/${encodeURIComponent(id)}`, { helping }),
    removeClient: (id: string) => del<{ clients: ClientView[] }>(`/api/v1/helpers/clients/${encodeURIComponent(id)}`),
    /** Сказать текст колонкой: `voice` — голосом персонажа (`own`) или Алисы; без него — как настроена речь. */
    say: (text: string, voice?: 'own' | 'alice') => post<{ outcome: string }>('/api/v1/station/sessions/latest/say', { text, voice }),
    timers: (device?: string, signal?: AbortSignal) =>
        get<{ device?: string | null; timers: TimerView[] }>(`/api/v1/station/timers${device ? `?device=${encodeURIComponent(device)}` : ''}`, signal),
    player: (device?: string, signal?: AbortSignal) => get<NowPlaying>(`/api/v1/station/player${device ? `?device=${encodeURIComponent(device)}` : ''}`, signal),
    playerCommand: (action: PlayerCommand, device?: string) =>
        post<{ pushed: number; said?: string }>(`/api/v1/station/player/${action}${device ? `?device=${encodeURIComponent(device)}` : ''}`),
    stations: () => get<Station[]>('/api/v1/stations'),
    // Журнал запросов: что спрашивали и что ответили, по странице за раз; сколько дней его хранить.
    requests: (query: { limit?: number; before?: string; device?: string } = {}) => {
        const params = new URLSearchParams();
        if (query.limit) params.set('limit', String(query.limit));
        if (query.before) params.set('before', query.before);
        if (query.device) params.set('device', query.device);
        const search = params.toString();
        return get<{ requests: RequestView[]; keepDays: number }>(`/api/v1/requests${search ? `?${search}` : ''}`);
    },
    keepRequests: (days: number) => put<{ days: number }>('/api/v1/requests/keep', { days }),
    /**
     * Настройка «Мышления» (docs/plans/thinking.md, «Everything is a setting»): целиком или частью, `{}` — снова как по
     * умолчанию. Действует со следующей фразы. Тому, кому можно менять настройки шлюза.
     */
    thinkingSettings: () => get<ThinkingSettingsView>('/api/v1/thinking/settings'),
    setThinkingSettings: (settings: Record<string, unknown>) => put<ThinkingSettingsView>('/api/v1/thinking/settings', settings),
    /** Числа строк ходов за последние 14 дней: только голос или только текст, один вариант карточки или кругов. По праву на журнал. */
    thinkingStats: (query: { mode?: 'voice' | 'text'; variant?: string } = {}, signal?: AbortSignal) => {
        const params = new URLSearchParams();
        if (query.mode) params.set('mode', query.mode);
        if (query.variant) params.set('variant', query.variant);
        const search = params.toString();
        return get<ThinkingStats>(`/api/v1/thinking/stats${search ? `?${search}` : ''}`, signal);
    },
    updateStation: (device: string, change: { status?: Station['status']; name?: string; model?: string | null; color?: string | null; sticker?: boolean | null }) =>
        patch<Station>(`/api/v1/stations/${encodeURIComponent(device)}`, change),
    /** Забыть колонку в списке, ничего не меняя на ней: её адрес неизвестен, перехода `forget` не сделать. */
    forgetStation: (device: string) => del<unknown>(`/api/v1/stations/${encodeURIComponent(device)}`),
    // Подключение колонки из пульта (gateway/src/stations/connect)
    /** gateway — адреса этого шлюза в домашней сети, как их наберёт колонка (пусто в Docker). */
    /** port — на какой порт колонка пойдёт, если адрес шлюза введён без порта: порт самого шлюза. */
    /** `whyNone` — ничего не нашлось на Windows: что на этом компьютере может закрывать поиск (брандмауэр, общедоступная сеть). */
    /** `homes` — DuoWave на компьютерах и серверах, что объявляют себя (`_duowave._tcp`, этап 6 плана home-setup-flow). */
    /**
     * `asked` — поиск начал человек (шаг «Где», подключение колонки, «Искать снова»). Без него, пока новый Mac ещё не
     * спрашивал про домашнюю сеть, шлюз отвечает пустым списком и в сеть не идёт: окно macOS — только после шага
     * «Разрешения» (docs/plans/permissions.md). Карточки, что ищут сами (стол), его не ставят.
     */
    discoverStations: (asked = false) =>
        get<{ stations: FoundStation[]; homes?: FoundStation[]; gateway?: string[]; port?: number; whyNone?: string }>(
            `/api/v1/stations/connect/discover${asked ? '?asked=1' : ''}`,
        ),
    /** Подключённые колонки, которые всё ещё ходят на прежний порт этого компьютера: шлюз с тех пор сменил порт. */
    movedGateway: () => get<MovedGateway[]>('/api/v1/stations/connect/moved'),
    /** Windows: профиль сети, брандмауэр и правила для DuoWave — что мешает колонке и другим достучаться до компьютера. */
    // Брандмауэр — этого компьютера: из окна дома (`?via=`) запрос идёт его шлюзу мимо прохода, не центру (22.11: в окне
    // дома на Windows кнопка «Разрешить в брандмауэре» ничего не делала — вопрос уходил колонке).
    windowsNetwork: () => ownCall<WindowsNetworkView>('GET', '/api/v1/system/windows-network'),
    /** «Отчёт для разработчика»: версия, система, сеть Windows и конец журнала шлюза — без секретов и личных путей. */
    developerReport: () => get<{ text: string }>('/api/v1/system/report'),
    /** Windows: одно разрешение DuoWave в брандмауэре для частной сети — Windows спросит права на экране компьютера. */
    allowWindowsFirewall: () => ownCall<WindowsNetworkView>('POST', '/api/v1/system/windows-network/allow', {}),
    /** Разрешения этого компьютера (docs/plans/permissions.md): всегда шлюзу этого компьютера, мимо прохода. */
    /** `fresh` — человек мог только что поменять настройки системы: сеть Windows смотрится заново, а не раз в полминуты. */
    permissions: (fresh = false) => ownCall<PermissionsView>('GET', `/api/v1/permissions${fresh ? '?fresh=1' : ''}`),
    /** Вопрос самой системы (macOS): локальная сеть или микрофон. Ответ человека придёт в списке позже. */
    askPermission: (item: PermissionItem) => ownCall<PermissionsView>('POST', `/api/v1/permissions/${item}/ask`, {}),
    /** Брандмауэр пускает DuoWave: окно системы (UAC на Windows, пароль на Linux). */
    allowPermission: (item: PermissionItem) => ownCall<PermissionsView>('POST', `/api/v1/permissions/${item}/allow`, {}),
    /** Настройки системы на нужной странице; на Mac — с окном-подсказкой рядом. */
    openPermission: (item: PermissionItem, guide: boolean) =>
        ownCall<PermissionsView>('POST', `/api/v1/permissions/${item}/open`, { guide }),
    /** Окно-подсказка рядом с «Системными настройками»: показать или закрыть. */
    permissionGuide: (item: PermissionItem, show: boolean) =>
        ownCall<{ shown: boolean }>('POST', `/api/v1/permissions/${item}/guide`, { show }),
    // Dictation (docs/plans/dictation.md): always this computer's own gateway, past the pass. The key, the microphone
    // and the words are this machine's; the gateway takes only a caller on it with the settings right.
    dictation: () => ownCall<DictationView>('GET', '/api/v1/dictation'),
    /** The whole settings object; 400 for a key that types or an unknown language, 409 without the app. */
    setDictation: (settings: DictationSettings) => ownCall<DictationView>('PUT', '/api/v1/dictation', settings),
    /** «Попробовать»: the next dictation is shown, never inserted; `now` starts it at once, hands-free. */
    tryDictation: (now: boolean) => ownCall<{ waiting: boolean; ending?: DictationEnding }>('POST', '/api/v1/dictation/try', { now }),
    /** The stop button: finish and insert, or `cancel` and drop it (and a «Попробовать» still waiting). */
    finishDictation: (cancel: boolean) => ownCall<DictationView>('POST', '/api/v1/dictation/finish', { cancel }),
    /** The key set now rests while the key window records a new one: pressing it starts no dictation. 60 s at most. */
    pauseDictation: (paused: boolean) => ownCall<DictationView>('POST', '/api/v1/dictation/pause', { paused }),
    /** The system's Accessibility question, or (`open`, a Mac) its list in System Settings. */
    trustDictation: (open: boolean) => ownCall<DictationView>('POST', '/api/v1/dictation/trust', { open }),
    lastDictation: () => ownCall<DictationLast | null>('GET', '/api/v1/dictation/last'),
    /** «Распознать ещё раз»: a kept sound is recognised, its text goes to the clipboard. */
    recognizeKeptDictation: (id: string) =>
        ownCall<{ waiting: boolean; ending?: DictationEnding }>('POST', `/api/v1/dictation/kept/${encodeURIComponent(id)}/recognize`, {}),
    deleteKeptDictation: (id: string) => ownCall<DictationView>('DELETE', `/api/v1/dictation/kept/${encodeURIComponent(id)}`),
    copyLastDictation: () => ownCall<{ copied: boolean }>('POST', '/api/v1/dictation/last/copy', {}),
    // Call notes (docs/plans/hearing-core-and-apps.md, stage 3): this computer's own gateway, as dictation. The sound,
    // the transcript and the notes stay on this machine; only the notes' model may be in the cloud.
    meetings: () => ownCall<MeetingsView>('GET', '/api/v1/meetings'),
    /** The whole settings object; 400 for an unknown language or kind of notes. */
    setMeetings: (settings: MeetingsSettings) => ownCall<MeetingsView>('PUT', '/api/v1/meetings', settings),
    /** «Начать запись»: 409 when nothing hears, a meeting goes already, or the microphone would not open. */
    startMeeting: () => ownCall<MeetingsView>('POST', '/api/v1/meetings/start', {}),
    /** «Остановить»: the last pieces are recognised, then the meeting is saved. */
    stopMeeting: () => ownCall<{ id: string; lengthMs: number; lines: number }>('POST', '/api/v1/meetings/stop', {}),
    meeting: (id: string) => ownCall<MeetingWhole>('GET', `/api/v1/meetings/${encodeURIComponent(id)}`),
    deleteMeeting: (id: string) => ownCall<MeetingsView>('DELETE', `/api/v1/meetings/${encodeURIComponent(id)}`),
    /** «Сделать заметки»: `template` none — the one in the settings. Answers when they are written (a few minutes at most). */
    meetingNotes: (id: string, template?: string) =>
        ownCall<{ template: string; text: string }>('POST', `/api/v1/meetings/${encodeURIComponent(id)}/notes`, template ? { template } : {}),
    /** «Показать в папке»: the meeting's folder in Finder or Explorer. */
    revealMeeting: (id: string) => ownCall<{ shown: boolean }>('POST', `/api/v1/meetings/${encodeURIComponent(id)}/reveal`, {}),
    // «Управление экраном» (docs/plans/touch.md): this computer's own gateway, past the pass — the screen, the model and the rights
    // are its own.
    touch: () => ownCall<TouchView>('GET', '/api/v1/touch'),
    /** Any part of the settings; 409 for a gateway without the app. */
    setTouch: (change: Partial<TouchSettings>) => ownCall<TouchView>('PUT', '/api/v1/touch', change),
    /** «Проверить снова»: the chip and the memory read again. */
    checkTouch: () => ownCall<TouchView>('POST', '/api/v1/touch/check', {}),
    /** «Скачать»: the model and its environments in the background; 409 when the Mac does not take it. */
    installTouch: () => ownCall<TouchView>('POST', '/api/v1/touch/install', {}),
    /** «Отменить»: what came down stays for the next try. */
    cancelTouch: () => ownCall<TouchView>('POST', '/api/v1/touch/cancel', {}),
    /** «Повторить»: the server's falls and the last error forgotten. */
    retryTouch: () => ownCall<TouchView>('POST', '/api/v1/touch/retry', {}),
    /** «Удалить модель»: 409 while a work acts or the model comes down. */
    removeTouchModel: () => ownCall<TouchView>('DELETE', '/api/v1/touch/model'),
    /** «Разрешить»: the system's question and System Settings' pane; `screen` — «Запись экрана». */
    touchRights: () => ownCall<TouchRightsView>('GET', '/api/v1/touch/rights'),
    setTouchRights: (change: Partial<TouchRights>) => ownCall<TouchRightsView>('PUT', '/api/v1/touch/rights', change),
    /** A command typed on the page, as one said by the key: what DuoWave says, and the work. */
    touchNotes: () => ownCall<TouchNotes>('GET', '/api/v1/touch/notes'),
    /** The notes whole: an app without notes goes. */
    setTouchNotes: (notes: TouchNotes) => ownCall<TouchNotes>('PUT', '/api/v1/touch/notes', notes),
    touchCommand: (text: string) => ownCall<{ said: string; work: string }>('POST', '/api/v1/touch/command', { text }),
    /** The try of ScreenWave's window of first steps: DuoWave steps aside, the instant command acts on the app behind. */
    touchSetupTry: (text: string) => ownCall<{ said: string; work: string }>('POST', '/api/v1/touch/command', { text, aside: true }),
    /** «Попробовать без нажатий»: planned once on the real screen and drawn, nothing pressed. */
    touchTry: (text: string) => ownCall<{ said: string; work: string }>('POST', '/api/v1/touch/try', { text }),
    /** The work that acts stops, as Escape does. */
    stopTouch: () => ownCall<TouchView>('POST', '/api/v1/touch/stop', {}),
    /** «Управлять голосом» (docs/plans/touch-voice.md): every phrase goes to the screen until «хватит» or a minute of quiet. */
    touchListen: () => ownCall<{ listening: boolean }>('POST', '/api/v1/touch/listen', {}),
    /** «Хватит»: the session ends, a command already said goes on. */
    touchListenStop: () => ownCall<{ listening: boolean }>('DELETE', '/api/v1/touch/listen'),
    /** «Безопасность Windows» на странице, где Smart App Control: решает человек, шлюз ничего не меняет. */
    openWindowsSecurity: () => ownCall<{ opened: boolean }>('POST', '/api/v1/system/windows-security/open', {}),
    /** `password` — свой пароль root колонки, когда пустой не подошёл: шлюз хранит его зашифрованным, только если подошёл. */
    checkStation: (address: string, gateway?: string, password?: string) =>
        post<StationCheck>('/api/v1/stations/connect/check', { address, gateway, password }),
    connectStation: (address: string, gateway: string) => post<ConnectJob>('/api/v1/stations/connect', { address, gateway }),
    /** previous — «как было» перед последним подключением; yandex — без шлюза, как до любого. */
    restoreStation: (address: string, to: 'previous' | 'yandex' = 'yandex') => post<ConnectJob>('/api/v1/stations/connect/restore', { address, to }),
    /** «Выключить» чужой мод на колонке его же выключателем; потом пульт смотрит колонку снова. */
    turnOffStationMod: (address: string, id: string) => post<{ turnedOff: string }>('/api/v1/stations/connect/turn-off', { address, id }),
    uninstallStation: (address: string) => post<ConnectJob>('/api/v1/stations/connect/uninstall', { address }),
    connectJob: (id: string) => get<ConnectJob>(`/api/v1/stations/connect/jobs/${encodeURIComponent(id)}`),
    // Вход
    panelState: () => get<{ configured: boolean; accounts: number; needsCode: boolean; station?: boolean; windowOnly?: boolean }>('/api/v1/auth/state'),
    /**
     * Сессия окна приложения без пароля (docs/plans/onboarding-computer.md, часть K): ключ окна — своему шлюзу, в своём
     * заголовке. `fresh` — владелец компьютера заведён только что: дальше первые шаги.
     */
    windowSession: (key: string) =>
        fetch(gw('/api/v1/auth/window'), {
            method: 'POST',
            headers: { Accept: 'application/json', 'Content-Type': 'application/json', 'X-DuoWave-Window': key },
            body: '{}',
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: { token: string; user: PanelUser; fresh?: boolean } }).message;
        }),
    /** Первый пароль владельца компьютера: старого нет (часть K). */
    setFirstPassword: (next: string) => put<{ token: string }>('/api/v1/auth/password', { next }),
    setup: (password: string, code?: string) => post<{ token: string; user: PanelUser }>('/api/v1/auth/setup', { password, code }),
    /**
     * Вход паролем. Снаружи (через пересылку дома) ответ — `{ next: 'code', ticket }`: дальше код из приложения
     * (`loginCode`); с запомненного устройства пароль пускает сразу.
     */
    login: (name: string | undefined, password: string) =>
        post<SignedIn | CodeNext>('/api/v1/auth/login', { name, password, device: deviceMark.get(), deviceName: deviceName() }),
    /** Второй шаг входа снаружи: код из приложения или резервный код. `remember` — запомнить устройство на 30 дней. */
    loginCode: (ticket: string, answer: { code?: string; recovery?: string }, remember: boolean) =>
        post<SignedIn & { device?: string }>('/api/v1/auth/login/code', { ticket, ...answer, remember, deviceName: deviceName() }),
    /** Свои коды входа снаружи: включены ли, сколько резервных кодов осталось. */
    factor: () => get<FactorView>('/api/v1/auth/factor'),
    /** Начать настройку кодов (только дома): секрет и адрес для QR. */
    factorBegin: () => post<{ secret: string; uri: string }>('/api/v1/auth/factor/begin'),
    /** Первый код из приложения включает коды. Ответ — десять резервных кодов, показываются один раз. */
    factorConfirm: (code: string) => post<{ recovery: string[] }>('/api/v1/auth/factor/confirm', { code }),
    factorOff: () => post<void>('/api/v1/auth/factor/off'),
    factorRecovery: () => post<{ recovery: string[] }>('/api/v1/auth/factor/recovery'),
    /** Устройства, запомненные для входа снаружи. */
    devices: () => get<RememberedDevice[]>('/api/v1/auth/devices'),
    forgetDevice: (id: string) => del<void>(`/api/v1/auth/devices/${encodeURIComponent(id)}`),
    /** Администратор выключает коды человека (только дома): тот настроит их заново. */
    resetFactor: (id: string) => post<void>(`/api/v1/users/${encodeURIComponent(id)}/factor/reset`),
    /** «Внешний пульт» и у кого из людей включены коды (администратору). */
    outsideAccess: () => get<OutsideAccess>('/api/v1/access/outside'),
    setOutsideAccess: (on: boolean) => put<{ on: boolean }>('/api/v1/access/outside', { on }),
    /** Пересылка, через которую идёт внешний пульт: её имя дома и на связи ли она. */
    outsideRelay: () => get<{ relay: OutsideRelay | null }>('/api/v1/helpers/outside'),
    /** «Войти и вернуться» of «Внешний пульт»: the DuoWave site's page for the relay key, and the sign-in to ask after. */
    outsideSignIn: () => post<SignInStart>('/api/v1/helpers/outside/signin', {}),
    /** «Ключ с сайта» pasted by hand: the hub pairs with DuoWave's relay. */
    outsideKey: (key: string) => post<{ relay: OutsideRelay | null }>('/api/v1/helpers/outside/key', { key }),
    /** «Подключить снаружи» на хабе: имя, ключ, пока он ждёт, устройства, которые звонят. Администратору. */
    dialKey: () => get<DialKey>('/api/v1/helpers/dial'),
    /** Новый одноразовый ключ на 15 минут, только из дома. */
    /** Новый ключ «Подключить снаружи». `person`: чей это телефон, устройство будет работать от его имени. */
    armDial: (person?: string) => post<DialKey>('/api/v1/helpers/dial/key', person ? { person } : {}),
    disarmDial: () => del<DialKey>('/api/v1/helpers/dial/key'),
    /** Хабы, которым этот компьютер звонит снаружи (у его собственного шлюза, `ownApi`). */
    dialHubs: (signal?: AbortSignal) => get<DialHub[]>('/api/v1/helpers/dials', signal),
    /** Подключиться к хабу по его строке из «Подключить снаружи». */
    addDialHub: (line: string) => post<{ dial?: DialHub; dials: DialHub[] }>('/api/v1/helpers/dials', { line }),
    forgetDialHub: (id: string) => del<DialHub[]>(`/api/v1/helpers/dials/${encodeURIComponent(id)}`),
    me: () => get<Me>('/api/v1/auth/me'),
    changePassword: (current: string, next: string) => put<{ token: string }>('/api/v1/auth/password', { current, next }),
    logoutEverywhere: () => post<void>('/api/v1/auth/logout-everywhere'),
    // Люди и права
    catalog: () => get<AccessCatalog>('/api/v1/access/catalog'),
    people: () => get<Person[]>('/api/v1/users'),
    addPerson: (person: { name: string; password?: string; role: Role }) => post<Person>('/api/v1/users', person),
    updatePerson: (
        id: string,
        change: Partial<{ name: string; role: Role; status: Person['status']; password: string; restrictions: Person['restrictions'] }>,
    ) => patch<Person>(`/api/v1/users/${id}`, change),
    removePerson: (id: string) => del<void>(`/api/v1/users/${id}`),
    household: () => get<HouseholdVoice>('/api/v1/household'),
    setHousehold: (value: { role?: Role; agent?: AgentByVoice }) => put<HouseholdVoice>('/api/v1/household', value),
    yesFrom: () => get<YesFrom>('/api/v1/household/yes'),
    setYesFrom: (change: Partial<Omit<YesFrom, 'change'>>) => put<YesFrom>('/api/v1/household/yes', change),
    apiKeys: () => get<ApiKey[]>('/api/v1/api-keys'),
    createApiKey: (name: string, grants: string[]) => post<{ key: ApiKey; secret: string }>('/api/v1/api-keys', { name, grants }),
    revokeApiKey: (id: string) => del<void>(`/api/v1/api-keys/${id}`),
    audit: (limit = 50) => get<AuditEntry[]>(`/api/v1/audit?limit=${limit}`),
    connectors: () => get<{ connectors: ConnectorView[]; kinds: Array<{ id: string; title: string }> }>('/api/v1/connectors'),
    // Подключения, которые настраиваются здесь: применяются сразу, без перезапуска шлюза.
    connectorSettings: (id: string) => get<ConnectorSettings>(`/api/v1/connectors/${encodeURIComponent(id)}/settings`),
    updateConnector: (id: string, change: Record<string, unknown>) =>
        put<ConnectorSettings>(`/api/v1/connectors/${encodeURIComponent(id)}/settings`, change),
    clearConnector: (id: string) => del<ConnectorSettings>(`/api/v1/connectors/${encodeURIComponent(id)}/settings`),
    checkConnector: (id: string) => post<ConnectorSettings>(`/api/v1/connectors/${encodeURIComponent(id)}/check`),
    telegramChats: () => get<TelegramStranger[]>('/api/v1/connectors/telegram/chats'),
    newsCatalog: () => get<NewsCatalog>('/api/v1/connectors/news/catalog'),
    previewFeed: (url: string) => post<FeedPreview>('/api/v1/connectors/news/preview', { url }),
    // Свой агент (docs/plans/own-agent/first-version.md): Hermes, OpenClaw или другой по адресу и ключу. Право — настраивать
    // подключения; подключить и отключить — ещё и давать ключи доступа: подключение делает агенту ключ DuoWave.
    /** Подключённые агенты. */
    agentLinks: (signal?: AbortSignal) => get<{ links: AgentLinkView[] }>('/api/v1/agent-links', signal),
    /** Проверить агента, не подключая: проверка прошла или нет — ответ 200, слова в `line`. */
    checkAgent: (address: string, key: string) => post<AgentCheck>('/api/v1/agent-links/check', { address, key }),
    /** Проверить и подключить: проверка не прошла — 422, его слова и есть то, что показать. */
    connectAgent: (address: string, key: string, model?: string) => post<AgentConnected>('/api/v1/agent-links', { address, key, model }),
    /** Отключить агента: его ключ к DuoWave перестаёт работать, его работы уходят из «Работ». */
    disconnectAgent: (id: string) => del<void>(`/api/v1/agent-links/${encodeURIComponent(id)}`),
    /** Скиллы дома (docs/plans/agent-first.md, §8). Шлюз постарше отвечает 404. */
    skills: () => get<{ skills: SkillView[]; removed: SkillView[] }>('/api/v1/skills'),
    switchSkill: (name: string, on: boolean) => put<void>(`/api/v1/skills/${encodeURIComponent(name)}`, { on }),
    removeSkill: (name: string) => del<void>(`/api/v1/skills/${encodeURIComponent(name)}`),
    restoreSkill: (name: string) => post<void>(`/api/v1/skills/${encodeURIComponent(name)}/restore`, {}),
    // «Наборы» (docs/plans/connections.md, §4 and §5): the home's sets, their removal, what they brought, Claude plugins in.
    sets: () => get<{ sets: SetView[] }>('/api/v1/sets'),
    /** Every skill of the set on or off. */
    switchSet: (id: string, on: boolean) => put<SetView>(`/api/v1/sets/${encodeURIComponent(id)}`, { on }),
    /** What each removal button takes away and what stays. */
    setRemoval: (id: string) => get<SetRemoval>(`/api/v1/sets/${encodeURIComponent(id)}/removal`),
    /** «Удалить набор»; with `apps` (the admin's) «Удалить набор и его приложения». The answer says what went. */
    removeSet: (id: string, apps = false) => del<SetRemoval>(`/api/v1/sets/${encodeURIComponent(id)}${apps ? '?apps=true' : ''}`),
    /** The panel installed an app or added a connection for this set: the set brought it. */
    noteSetMember: (id: string, kind: 'app' | 'connection', member: string) =>
        post<SetView>(`/api/v1/sets/${encodeURIComponent(id)}/members`, { kind, id: member }),
    /** A Claude plugin in as a set: by a GitHub link (one plugin of a list by `plugin` and `commit`), or a folder of this computer (the admin's). */
    importSet: (from: { github: string; plugin?: string; commit?: string } | { folder: string; plugin?: string }) => post<SetImport>('/api/v1/sets/import', from),
    /** A Claude plugin in from a `.zip`. */
    importSetZip: (file: Blob, plugin?: string) =>
        fetch(gw(`/api/v1/sets/import/zip${plugin ? `?${new URLSearchParams({ plugin })}` : ''}`), {
            method: 'POST',
            headers: { Accept: 'application/json', ...authHeaders(), 'Content-Type': 'application/zip' },
            body: file,
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: SetImport }).message;
        }),
    /** «Всегда можно» убрано: инструмент снова спрашивает разрешения. */
    forgetAgentAlways: (id: string, tool: string) =>
        del<void>(`/api/v1/agent-links/${encodeURIComponent(id)}/always/${encodeURIComponent(tool)}`),
    /** Поручить агенту задание: что сказать в ответ («Передала Hermes: …»). */
    /** «Кто берёт задачи». Шлюз постарше отвечает 404. */
    takers: (signal?: AbortSignal) => get<{ agents: ListedAgent[] }>('/api/v1/agents', signal),
    setTakersOrder: (order: string[]) => put<{ agents: ListedAgent[] }>('/api/v1/agents/order', { order }),
    setAgentTakes: (id: string, on: boolean) => put<AgentLinkView>(`/api/v1/agent-links/${encodeURIComponent(id)}/takes`, { on }),
    setSimpleAgent: (on: boolean) => put<{ links: AgentLinkView[] }>('/api/v1/agent-links/simple', { on }),
    agentTask: (id: string, task: string) => post<{ said: string; work?: string }>(`/api/v1/agent-links/${encodeURIComponent(id)}/task`, { task }),
    // The outbox (docs/plans/always-on.md, section 13): «Журнал» and how freely an agent speaks. An older gateway
    // answers 404: the agent's sheet shows neither.
    /** What the outbox did with the items of a source, the newest first. */
    outboxJournal: (source?: string, limit = 50, signal?: AbortSignal) =>
        get<OutboxLine[]>(`/api/v1/outbox?${new URLSearchParams({ ...(source ? { source } : {}), limit: String(limit) }).toString()}`, signal),
    outboxSettings: (signal?: AbortSignal) => get<OutboxSettings>('/api/v1/outbox/settings', signal),
    setAgentFreedom: (agent: string, freedom: AgentFreedom) => put<OutboxSettings>('/api/v1/outbox/settings', { agent, freedom }),
    setOutboxJudge: (judge: OutboxJudge) => put<OutboxSettings>('/api/v1/outbox/settings', { judge }),
    setQuietHours: (quiet: QuietHours) => put<OutboxSettings>('/api/v1/outbox/settings', { quiet }),
    setDoNotDisturb: (dnd: boolean) => put<OutboxSettings>('/api/v1/outbox/settings', { dnd }),
    /** «Europe/Lisbon»; empty: as on the hub itself. */
    setHomeZone: (zone: string) => put<OutboxSettings>('/api/v1/outbox/settings', { zone }),
    agentFirst: (signal?: AbortSignal) => get<AgentFirstView>('/api/v1/agent-first', signal),
    checkAgentFirst: () => post<AgentFirstView>('/api/v1/agent-first/check'),
    /** Малая модель «Чутья»; `null` — без неё. Новую шлюз сразу проверяет в фоне. */
    setAgentFirstSmall: (pick: { provider: string; model: string } | null) => put<AgentFirstView>('/api/v1/agent-first/small', pick ?? {}),
    /** Малая модель на фразах при задачах; «on» сначала проверяет её, до минуты, и не прошедшую не включает. */
    setAgentFirstAim: (mode: SenseAimMode) => put<AgentFirstView>('/api/v1/agent-first/aim', { mode }),
    /** The decision model of «Чутьё» (docs/plans/sense-decision-models.md, stage А): read, chosen or taken away, checked. */
    decider: (signal?: AbortSignal) => get<DeciderView>('/api/v1/agent-first/decider', signal),
    setDecider: (pick: BrainPick | null) => put<DeciderView>('/api/v1/agent-first/decider', pick ?? {}),
    checkDecider: () => post<DeciderView>('/api/v1/agent-first/decider/check'),
    /** The decision models tried beside the one in use: asked the same questions, their answers only written. */
    setSenseCandidates: (models: BrainPick[]) => put<AgentFirstView>('/api/v1/agent-first/candidates', { models }),
    senseNumbers: (signal?: AbortSignal) => get<SenseNumbers>('/api/v1/outbox/numbers', signal),
    // The event log of works on a computer (docs/plans/course-and-lessons.md): its export, the watch rules. A station
    // answers 503: the panel shows neither.
    worksExport: (signal?: AbortSignal) => get<WorksExport>('/api/v1/works/export', signal),
    setWorksExport: (setting: { on: boolean; url: string; level: WorksExportLevel }) => put<WorksExport>('/api/v1/works/export', setting),
    watchRules: (signal?: AbortSignal) => get<{ rules: WatchRule[] }>('/api/v1/works/watch-rules', signal),
    switchWatchRule: (id: string, on: boolean) => put<WatchRule>(`/api/v1/works/watch-rules/${encodeURIComponent(id)}`, { on }),
    watchWork: (id: string) => post<WatchedWork>(`/api/v1/works/${encodeURIComponent(id)}/watch`, {}),
    /** «Это надо было сказать» (`should_have_said`): said now when it may be. */
    outboxReaction: (id: string, reaction: 'skipped' | 'heard' | 'should_have_said') =>
        post<{ said: boolean }>(`/api/v1/outbox/${encodeURIComponent(id)}/reaction`, { reaction }),
    routerBudgets: (signal?: AbortSignal) => get<RouterBudgets>('/api/v1/router/budgets', signal),
    setRouterBudgets: (budgets: RouterBudgets) => put<RouterBudgets>('/api/v1/router/budgets', budgets),
    /** What an agent spent today against «Агент». */
    agentDay: (id: string, signal?: AbortSignal) => get<AgentDay>(`/api/v1/router/day?key=${encodeURIComponent(`agent:${id}`)}`, signal),
    // Встроенный агент (docs/plans/own-agent/home-agent.md, этап 1). Читать — право настраивать подключения;
    // включить, выключить, повторить и удалить — ещё и давать ключи доступа, как подключить агента. Шлюз постарше
    // отвечает 404: тогда «Подключения» прежние.
    /** Где он: скачивание, запуск, работа, сбой; сколько займёт. */
    ownAgent: (signal?: AbortSignal) => get<OwnAgentStatus>('/api/v1/own-agent', signal),
    /** «Включить»: машина скачивается и запускается в фоне, ответ — сразу. */
    ownAgentOn: () => post<OwnAgentStatus>('/api/v1/own-agent/on'),
    /** «Выключить»: машина останавливается, её файлы остаются. */
    ownAgentOff: () => post<OwnAgentStatus>('/api/v1/own-agent/off'),
    /** «Повторить» после трёх сбоев. */
    ownAgentRetry: () => post<OwnAgentStatus>('/api/v1/own-agent/retry'),
    /** A step's button: the system's own installer starts, `running` says it is at work. */
    ownAgentSetup: (step: string) => post<OwnAgentStatus>('/api/v1/own-agent/setup', { step }),
    /** «Удалить»: машина, её файлы и подключение; заметки Hermes — тоже, если не `keepNotes`. */
    ownAgentRemove: (keepNotes: boolean, box?: string) => {
        const query = new URLSearchParams({ ...(keepNotes ? { notes: 'keep' } : {}), ...(box ? { box } : {}) }).toString();
        return del<OwnAgentStatus>(`/api/v1/own-agent${query ? `?${query}` : ''}`);
    },
    /** «Какая машина»: выбранная работает дальше, прежняя останавливается, её файлы остаются. */
    ownAgentChoose: (box: string) => put<OwnAgentStatus>('/api/v1/own-agent/box', { box }),
    /** «Память и диск машины» (stage 10): the same right as reading the agent. */
    ownAgentMachine: (signal?: AbortSignal) => get<OwnAgentMachine>('/api/v1/own-agent/machine', signal),
    /** The last `lines` lines of its log, oldest first (200 when not given, 1000 at most); no log yet — none. */
    ownAgentLog: (kind: OwnAgentLogKind, lines?: number, signal?: AbortSignal) =>
        get<{ lines: string[] }>(
            `/api/v1/own-agent/log?${new URLSearchParams({ kind, ...(lines ? { lines: String(lines) } : {}) })}`,
            signal,
        ),
    /** «Что ему можно» (stage 10). */
    ownAgentRights: (signal?: AbortSignal) => get<OwnAgentRights>('/api/v1/own-agent/rights', signal),
    /** A part of the rights; the answer is the whole. Takes the right to change the agent. */
    setOwnAgentRights: (change: OwnAgentRightsChange) => put<OwnAgentRights>('/api/v1/own-agent/rights', change),
    // «Обновления»: the whole home, asked at its hub. An older hub has no such list (404).
    homeUpdates: () => hubNow<HomeUpdates>('GET', '/api/v1/home/updates'),
    checkHomeUpdates: () => hubNow<HomeUpdates>('POST', '/api/v1/home/updates/check', {}),
    /** «Обновить всё». `alone`: the speaker from the feed, without its computer. */
    installHomeUpdates: (alone = false) => hubNow<HomeUpdates>('POST', '/api/v1/home/updates/install', { alone }),
    /** What has not begun does not begin; what sleeps does not get it at its return. */
    callOffHomeUpdates: () => hubNow<HomeUpdates>('DELETE', '/api/v1/home/updates/install'),
    setSpeakerAutoUpdate: (on: boolean) => hubNow<HomeUpdates>('PUT', '/api/v1/home/updates/auto', { on }),
    updates: () => get<UpdateStatus>('/api/v1/updates'),
    checkUpdates: () => post<UpdateStatus>('/api/v1/updates/check'),
    installUpdate: () => post<UpdateStatus>('/api/v1/updates/install'),
    /** «Поставить без компьютера» на колонке, которую обычно обновляет компьютер (owner 20.11). */
    installUpdateAlone: () => post<UpdateStatus>('/api/v1/updates/install-alone'),
    /** Обновления самого этого компьютера из окна колонки (`?via=`): мимо прохода, у своего шлюза. */
    ownUpdates: () => ownCall<UpdateStatus>('GET', '/api/v1/updates'),
    ownCheckUpdates: () => ownCall<UpdateStatus>('POST', '/api/v1/updates/check', {}),
    ownInstallUpdate: () => ownCall<UpdateStatus>('POST', '/api/v1/updates/install', {}),
    // Магазин моделей: каталог с реальностью, скачивание, активация, рестарты серверов.
    models: () => get<ModelsView>('/api/v1/models'),
    installVoice: (id: string) => post<DownloadState>(`/api/v1/models/tts/${encodeURIComponent(id)}/install`),
    cancelVoice: (id: string) => post<{ canceled: boolean }>(`/api/v1/models/tts/${encodeURIComponent(id)}/cancel`),
    uninstallVoice: (id: string) => del<{ deleted: boolean }>(`/api/v1/models/tts/${encodeURIComponent(id)}`),
    placeSileroFile: (file: File) =>
        fetch(gw(`/api/v1/models/tts/silero/file?name=${encodeURIComponent(file.name)}`), {
            method: 'POST',
            headers: { ...authHeaders(), 'Content-Type': 'application/octet-stream' },
            body: file,
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return (await response.json()) as { message: { placed: boolean } | null };
        }),
    /**
     * Выбрать голос. Без модели или файла — 409 с needs в errors (needsOf); с install — шлюз ставит их и включит голос
     * сам (202, pending). Памяти впритык — 428; тот же запрос с anyway включает всё равно.
     */
    activateTts: (modelId: string, voiceId?: string, anyway = false, install = false) =>
        post<{ needsRestart?: boolean; pending?: TtsPending | null }>('/api/v1/models/tts/activate', {
            modelId,
            voiceId,
            ...(anyway ? { anyway: true } : {}),
            ...(install ? { install: true } : {}),
        }),
    /** Забыть отложенный выбор голоса: модель доставится, но голос сам не включится. */
    /** Забыть отложенный голос; `stopped` — шлюз снял и задание, которого он ждал (скачивание модели, п. 68). */
    cancelTtsPending: () => del<{ forgotten?: boolean; stopped?: boolean } | null>('/api/v1/models/tts/pending'),
    /** Голос колонки, пока компьютер даёт ей свой (gateway/src/models/home_voice.rs). */
    homeVoice: () => get<HomeVoice>('/api/v1/models/home-voice'),
    /** План голоса персонажа на Турбо (центр спрашивает его по связи дома); старый центр — 404. */
    homeVoicePlan: (of: { character?: string; package?: string }) =>
        get<HomeVoicePlan>(`/api/v1/home/voice?${new URLSearchParams(of.character ? { character: of.character } : { package: of.package ?? '' })}`),
    /**
     * Выбрать модель голоса персонажа на Турбо (по персонажу или по пакету, пока он не встал): центр помнит выбор.
     * WITHOUT_VOICE — без своего голоса; пустая строка — забыть выбор, модель возьмёт сам Турбо.
     */
    setHomeVoiceEngine: (of: { character?: string; package?: string }, engine: string) => put<HomeVoicePlan>('/api/v1/home/voice', { ...of, engine }),
    setHomeVoice: (voice: HomeVoice['chosen']) => post<HomeVoice>('/api/v1/models/home-voice', { voice }),
    /** Голос, который ждёт: у центра или у Турбо, что даёт голос (центр спрашивает его сам). Старый центр — 404. */
    homeVoiceWaiting: (signal?: AbortSignal) => get<HomeVoiceWaiting>('/api/v1/home/voice/pending', signal),
    /** Ответ ждущему голосу — там, где он ждёт; в ответе — что ждёт теперь. */
    answerHomeVoiceWaiting: (answer: HomeVoiceAnswer) => post<HomeVoiceWaiting>('/api/v1/home/voice/pending', { answer }),
    cloudSpeech: () => get<CloudSpeechView>('/api/v1/speech/cloud'),
    setCloudSpeech: (change: CloudSpeechChange) => put<CloudSpeechView>('/api/v1/speech/cloud', change),
    checkCloudSpeech: (part: CloudAsk) => post<{ problem?: string }>('/api/v1/speech/cloud/check', { part }),
    speechChoices: (part: CloudPart) => get<SpeechChoices>(`/api/v1/speech/choices?part=${part}`),
    /** What it needs first is a refusal: `speechNeeds`, `isTight`. The same press goes again with the answer. */
    chooseSpeech: (press: SpeechPress) => put<SpeechChoices>('/api/v1/speech/choices', press),
    /** The sound of a DuoWave voice, passed on by the hub: the panel plays sound only from the hub itself. */
    /** A service's voices to choose from: its own list, read with its key. */
    cloudVoices: (service: CloudService, model?: string, live = false) =>
        get<{ voices: NamedVoice[] }>(`/api/v1/speech/cloud/voices?service=${encodeURIComponent(service)}${model ? `&model=${encodeURIComponent(model)}` : ''}${live ? '&part=live' : ''}`),
    cloudVoiceSample: (id: string) => fetchAudio(`/api/v1/speech/cloud/voices/${encodeURIComponent(id)}/sample`),
    activateAsr: (id: string) => post<{ needsRestart: boolean }>('/api/v1/models/asr/activate', { id }),
    /** Распознавание на этом компьютере, лёгким запросом; local: null — распознаёт сервер. */
    localAsr: () => get<{ local: LocalAsr | null }>('/api/v1/models/asr/local'),
    variants: (signal?: AbortSignal) => get<VariantsView>('/api/v1/speech/variants', signal),
    setVariant: (change: VariantChange) => put<VariantsView>('/api/v1/speech/variants', change),
    localBrains: () => get<{ found: LocalBrainView[] }>('/api/v1/brain/local'),
    clientNow: (signal?: AbortSignal) => get<ClientNowView>('/api/v1/client/now', signal).then((now) => (inPhoneApp() ? withoutPages(now) : now)),
    /** Чат и проекты (docs/plans/own-agent/home-agent.md, этапы 6 и 8). */
    talkThreads: (signal?: AbortSignal) => get<ThreadsView>('/api/v1/talk/threads', signal),
    /** `about`: the lines about one result alone, and their answers. */
    talkLines: (thread: string, before?: number, signal?: AbortSignal, about?: string) =>
        get<ChatPageView>(`/api/v1/talk/threads/${encodeURIComponent(thread)}/messages?${new URLSearchParams({ ...(before ? { before: String(before) } : {}), ...(about ? { about } : {}) })}`, signal),
    createProject: (title: string, shared?: boolean) => post<ThreadView>('/api/v1/talk/threads', shared ? { title, shared } : { title }),
    updateProject: (id: string, change: { title?: string; archived?: boolean; sub?: string; workFolder?: string; shared?: boolean }) =>
        patch<ThreadView>(`/api/v1/talk/threads/${encodeURIComponent(id)}`, change),
    /** The board of «Проекты» (docs/plans/projects-board.md §3, §12): a row for every piece of work under way. */
    /** `many`: the home has several people (docs/plans/projects-board.md, §10); with one, sharing does not show. */
    board: (signal?: AbortSignal) => get<{ rows: BoardRow[]; many?: boolean }>('/api/v1/board', signal),
    /** A row's card: the plan, the works, the chips, the results, the rule line, what the caller may do. */
    boardCard: (row: string, signal?: AbortSignal) => get<BoardCard>(`/api/v1/board/${encodeURIComponent(row)}`, signal),
    /** `pause`, `resume`, `lead {to}`, `rule {rule, on}`, `promote`: the card again. */
    boardDo: (row: string, action: BoardAction) => post<BoardCard>(`/api/v1/board/${encodeURIComponent(row)}/do`, action),
    deleteProject: (id: string) => del<{ deleted: boolean }>(`/api/v1/talk/threads/${encodeURIComponent(id)}`),
    /** How many tasks and results go with a project: asked before it is deleted. */
    threadHolds: (id: string) => get<{ tasks: number; results: number }>(`/api/v1/talk/threads/${encodeURIComponent(id)}/holds`),
    // Tasks and what they made (docs/plans/task-threads.md, section 14).
    /** A page of tasks: the open ones first, then by their end. `timer`: those a timer began. */
    talkTasks: (asked: { project?: string | null; timer?: string; before?: number; limit?: number } = {}, signal?: AbortSignal) =>
        get<TaskPage>(`/api/v1/talk/tasks${queryOf(asked)}`, signal),
    talkTask: (id: string, signal?: AbortSignal) => get<TaskView>(taskPath(id), signal),
    /** «Поручить задачу»: a new task in these words, in the chat and by the agent chosen (none: whoever takes tasks). */
    newTask: (task: NewTask) => post<{ said: string; work: string }>('/api/v1/talk/tasks', task),
    /** «Сделать задачей»: the phrase behind a line of a chat as a task of its own. */
    taskOfLine: (line: number) => post<{ said: string; work: string }>('/api/v1/talk/tasks', { line }),
    taskTalk: (id: string, before?: number, signal?: AbortSignal) => get<TaskTalkView>(`${taskPath(id)}/messages${queryOf({ before })}`, signal),
    /** The row of a run's task, read again at `work.doing`. */
    workRow: (work: string, signal?: AbortSignal) => get<TaskRow>(`/api/v1/talk/works/${encodeURIComponent(work)}/row`, signal),
    /** The path of a screen run with its steps. */
    runPath: (work: string, signal?: AbortSignal) => get<RunPath>(`/api/v1/talk/works/${encodeURIComponent(work)}/path`, signal),
    /** «Передать агенту»: the words of a quick answer go to the task's agent. */
    taskGive: (id: string, line: number) => post<{ said: string; work: string }>(`${taskPath(id)}/give`, { line }),
    taskAgain: (id: string) => post<{ said: string; work: string }>(`${taskPath(id)}/again`),
    /** Into a project's chat; null: into the general one. */
    taskMove: (id: string, thread: string | null) => post<TaskRow>(`${taskPath(id)}/move`, { thread }),
    taskSeen: (id: string) => post<TaskRow>(`${taskPath(id)}/seen`),
    /** «Выполнено»; false: back to what waits for a check. */
    taskCheck: (id: string, passed: boolean) => post<TaskRow>(`${taskPath(id)}/check`, { passed }),
    taskRename: (id: string, title: string) => patch<TaskRow>(taskPath(id), { title }),
    taskDelete: (id: string) => del<{ deleted: boolean; results: number }>(taskPath(id)),
    results: (asked: { sort?: ResultSort; project?: string | null; before?: number; limit?: number } = {}, signal?: AbortSignal) =>
        get<ResultPage>(`/api/v1/talk/results${queryOf(asked)}`, signal),
    result: (id: string, version?: number, signal?: AbortSignal) => get<ResultOpened>(`${resultPath(id)}${queryOf({ version })}`, signal),
    /** «В результаты»: a line of a chat kept as a result. */
    keepResult: (line: number) => post<ResultView>('/api/v1/talk/results', { line }),
    /** A file of the home's folders as a result, for marks on it. */
    resultOf: (address: string) => post<ResultView>('/api/v1/talk/results', { address }),
    /** «В результаты» of a thing shown in the chat: it stands in «Основное» from now on. */
    keepShown: (result: string) => post<ResultView>('/api/v1/talk/results', { result }),
    /** «Показать снимок»: the thing stands under its answer now. */
    lineShow: (line: number, id: string) => post<ChatLineView>(`/api/v1/talk/messages/${line}/show`, { id }),
    shownRoom: (signal?: AbortSignal) => get<ShownRoomView>('/api/v1/talk/results/room', signal),
    setShownRoom: (gb: number) => put<ShownRoomView>('/api/v1/talk/results/room', { gb }),
    resultRename: (id: string, title: string) => patch<ResultView>(resultPath(id), { title }),
    resultRemove: (id: string) => del<ResultView>(resultPath(id)),
    resultBack: (id: string) => post<ResultView>(`${resultPath(id)}/back`),
    resultSeen: (id: string) => post<ResultView>(`${resultPath(id)}/seen`),
    /** «Обновить»: the tool of a connection's window is asked again; a fresh answer is a new version. */
    resultRefresh: (id: string) => post<ResultView>(`${resultPath(id)}/refresh`),
    resultRestore: (id: string, version: number) => post<ResultView>(`${resultPath(id)}/restore`, { version }),
    /** «Заменить в папке», with the others of its task named; `anyway`: over what the person changed there meanwhile. */
    resultPut: (id: string, version: number, others: string[] = [], anyway = false) => post<ResultPut>(`${resultPath(id)}/put`, { version, with: others, anyway }),
    resultBeside: (id: string, version: number, others: string[] = []) => post<ResultPut>(`${resultPath(id)}/beside`, { version, with: others }),
    resultUnput: (id: string) => post<ResultPut>(`${resultPath(id)}/unput`),
    resultText: (id: string, version: number, head: boolean, signal?: AbortSignal) => get<ReadView>(`${resultPath(id)}/text${queryOf({ version, head })}`, signal),
    resultMedia: (id: string, version: number, signal?: AbortSignal) => get<MediaLink>(`${resultPath(id)}/media${queryOf({ version })}`, signal),
    /**
     * The page's address for a while; asked again, the same one lives on. `at`: where this panel is, for the page's own
     * data. `browser`: for a browser of the person's own, a page of the gateway's with this one in its frame.
     */
    resultPage: (id: string, version: number, at: string, browser?: boolean) => post<ResultPlace>(`${resultPath(id)}/page`, { version, at, browser }),
    /** The window's ticket for what it draws, once. */
    shotOpen: (ticket: string, at: string) => post<ShotGiven>('/api/v1/talk/shot', { ticket, at }),
    shotSaid: (key: string, said: ShotSaid) => post<unknown>(shotPath(key), said),
    /** A copy in «Документы». */
    resultSave: (id: string, version: number) => post<{ address: string; name: string }>(`${resultPath(id)}/save`, { version }),
    /** Ключ вещи мастерской — сразу в хранилище секретов: в слова чата и в модель он не попадает. */
    /** Ключи и поля, которых ждёт вещь мастерской, разом: ключи — в хранилище секретов. `waits` — сколько ещё ждёт. */
    saveChatFields: (thread: string, draft: string, values: Record<string, unknown>) =>
        post<{ saved: boolean; waits: number }>(`/api/v1/talk/threads/${encodeURIComponent(thread)}/settings`, { draft, values }),
    /** Ответ на карточку дел: один раз; второй раз приходит карточка как есть. */
    answerOffer: (line: number, answer: { start: number } | { decline: true } | { resume: true }) =>
        post<{ answer?: ChatOfferAnswer }>(`/api/v1/talk/offers/${line}`, answer),
    /** Файлы, что ждут отправки, по id: брошенные на окно приложения (`talk.dropped`). */
    heldFiles: (ids: string[]) => get<HeldFile[]>(`/api/v1/talk/files?${new URLSearchParams({ ids: ids.join(',') })}`),
    /** A frame of a held film the hub cannot cut itself. */
    giveFrame: (id: string, at: number, shot: Blob) => sendBytes<{ kept: boolean }>(`/api/v1/talk/files/${encodeURIComponent(id)}/frame?at=${at}`, shot, () => undefined),
    /** Whether the system's window to pick files opens here: the app's window on the hub's own computer. */
    filesRoom: () => get<{ room: number | null; pick: boolean }>('/api/v1/talk/files/room'),
    /** That window: the picked files are held by their paths, nothing is uploaded. */
    pickFiles: () => post<{ held: HeldFile[]; noRoom: boolean }>('/api/v1/talk/files/pick'),
    /** Крестик значка: файл уходит из места ожидания. */
    forgetHeldFile: (id: string) => del<{ removed: string }>(`/api/v1/talk/files/${encodeURIComponent(id)}`),
    /** What the panel shows now, a project, a task, a result, a regular task: the app's ear says its phrases there. */
    talkFocus: (shown: TalkAt | null) =>
        put<{ ok: boolean }>('/api/v1/talk/focus', { thread: shown?.thread ?? null, task: shown?.task, about: shown?.about, timer: shown?.timer }),
    clientTap: (card: string, tap: string, input?: unknown) => post<ClientTapped>('/api/v1/client/tap', { card, tap, with: input ?? {}, value: input ?? {} }),
    /**
     * Лента и нажатие от имени другого клиента (`X-DuoWave-Client`): полоса поверх окон рисует не все детали, и её
     * опасное «да» хаб заменяет на «Подтвердить на компьютере».
     */
    clientNowAs: (client: string, signal?: AbortSignal) =>
        fetch(gw('/api/v1/client/now'), { headers: { Accept: 'application/json', ...authHeaders(), 'X-DuoWave-Client': client }, signal }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: ClientNowView }).message;
        }),
    clientTapAs: (client: string, card: string, tap: string, input?: unknown) =>
        fetch(gw('/api/v1/client/tap'), {
            method: 'POST',
            headers: { Accept: 'application/json', 'Content-Type': 'application/json', ...authHeaders(), 'X-DuoWave-Client': client },
            body: JSON.stringify({ card, tap, with: input ?? {}, value: input ?? {} }),
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: ClientTapped }).message;
        }),
    restartServer: (which: 'asr' | 'tts') => post<{ restarted: boolean }>(`/api/v1/models/servers/${which}/restart`),
    // Свой голос: модели, дубли, отпечаток. Выбор голоса — тот же activateTts с id `own:<голос>`; при памяти впритык
    // шлюз отвечает 428 с предупреждением, и тот же запрос с anyway запускает всё равно.
    voiceLab: () => get<VoiceLabView>('/api/v1/voice-lab'),
    voiceLabRecheck: () => post<VoiceLabView>('/api/v1/voice-lab/platform/recheck'),
    installEngine: (id: CloneEngineId) => post<VoiceLabJob>(`/api/v1/voice-lab/engines/${id}/install`),
    /**
     * Голос пульта: WAV 16 кГц моно до 15 с → «Слух» шлюза (тот же, что у колонки). `heard` — где слышали: дома или в
     * облаке. `piece` — какой это кусок мысли (с 1): шлюз отвечает, кончилась ли мысль и сколько ждать продолжения
     * (`thought`; шлюз постарше его не присылает).
     */
    listen: (wav: Blob, piece = 1) =>
        homeFetch(`/api/v1/listen?piece=${piece}`, {
            method: 'POST',
            headers: { ...authHeaders(), 'Content-Type': 'audio/wav' },
            body: wav,
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: { text: string; heard: 'home' | 'cloud'; thought?: Thought; model?: string } }).message;
        }),
    addTake: (wav: Blob, passage?: number) =>
        fetch(gw(`/api/v1/voice-lab/draft/takes${passage ? `?passage=${passage}` : ''}`), {
            method: 'POST',
            headers: { ...authHeaders(), 'Content-Type': 'audio/wav' },
            body: wav,
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: VoiceLabTake }).message;
        }),
    removeTake: (n: number) => del<{ deleted: boolean }>(`/api/v1/voice-lab/draft/takes/${n}`),
    clearDraft: () => del<{ cleared: boolean }>('/api/v1/voice-lab/draft'),
    imprint: (engine: CloneEngineId, name: string, anyway = false) =>
        post<VoiceLabJob>('/api/v1/voice-lab/imprint', { engine, name, ...(anyway ? { anyway: true } : {}) }),
    stopVoiceJob: () => post<{ stopped: boolean }>('/api/v1/voice-lab/job/stop'),
    renameVoice: (id: string, name: string) => patch<OwnVoice>(`/api/v1/voice-lab/voices/${encodeURIComponent(id)}`, { name }),
    deleteVoice: (id: string) => del<{ deleted: boolean }>(`/api/v1/voice-lab/voices/${encodeURIComponent(id)}`),
    takeAudio: (n: number) => fetchAudio(`/api/v1/voice-lab/draft/takes/${n}`),
    sampleAudio: (id: string, n: number) => fetchAudio(`/api/v1/voice-lab/voices/${encodeURIComponent(id)}/samples/${n}`),
    /** Свой голос заново под другую модель — из записей, что хранятся с голосом. */
    reimprintVoice: (id: string, engine: string) =>
        post<VoiceLabJob>(`/api/v1/voice-lab/voices/${encodeURIComponent(id)}/reimprint`, { engine }),
    // Характер Алисы: применяется со следующего вопроса, без рестарта.
    brain: () => get<BrainView>('/api/v1/brain'),
    addProvider: (input: ProviderInput) => post<ProviderView>('/api/v1/brain/providers', input),
    updateProvider: (id: string, input: ProviderInput) => patch<ProviderView>(`/api/v1/brain/providers/${encodeURIComponent(id)}`, input),
    removeProvider: (id: string) => del<void>(`/api/v1/brain/providers/${encodeURIComponent(id)}`),
    checkProvider: (id: string, model?: string) => post<ProviderCheck>(`/api/v1/brain/providers/${encodeURIComponent(id)}/check`, model ? { model } : {}),
    providerModels: (id: string) => post<{ models: string[] }>(`/api/v1/brain/providers/${encodeURIComponent(id)}/models`),
    /** A provider's decision models named by hand, the whole list: a model server tells a decision model from no other. */
    setDecisionModels: (id: string, models: string[]) =>
        put<ProviderView>(`/api/v1/brain/providers/${encodeURIComponent(id)}/decision-models`, { models }),
    /**
     * Вход провайдера. DuoWave берёт ещё `invite` — код приглашения (шлюз запомнит его до удачного входа) и `client` —
     * имя устройства для ключа; без них шлюз возьмёт запомненный код и имя компьютера.
     */
    signInProvider: (id: string, extra?: { invite?: string; client?: string }) =>
        post<SignInStart>(`/api/v1/brain/providers/${encodeURIComponent(id)}/signin`, extra ?? {}),
    /**
     * A page of DuoWave's cabinet for the person's browser: the hub adds the way back to this page and the panel's
     * language, and from then on asks the account often, so what was done there shows here.
     */
    accountLink: (name: AccountPage, returnUrl: string, lang: string, use?: DuowaveUse) =>
        post<{ url: string }>('/api/v1/brain/account/link', { name, returnUrl, lang, use }),
    /** The person's answer at a budget's end: their own key takes the use over, or it waits. Holds until the budget has room. */
    accountChoose: (use: DuowaveUse, choice: 'own' | 'wait') => put<BrainView>('/api/v1/brain/account/choice', { use, choice }),
    /** Код приглашения DuoWave для следующего входа; null — забыть. */
    setInvite: (code: string | null) => put<BrainView>('/api/v1/brain/invite', { code }),
    /** DuoWave's subscription on or off: a developer's hidden option until it is checked. */
    setSubscription: (enabled: boolean) => put<BrainView>('/api/v1/brain/subscription', { enabled }),
    signInStatus: (id: string) => get<SignInStatus>(`/api/v1/oauth/${encodeURIComponent(id)}`),
    /** Код со страницы сервиса или адрес страницы после входа — с другого устройства. */
    completeSignIn: (id: string, text: string) => post<{ title: string; note?: string }>('/api/v1/oauth/complete', { id, text }),
    /** `backup`: null — «не нужна» (шлюз сам больше не ставит); 'auto' — «пусть выберет шлюз» (только при `autoBackup`). */
    /** `'auto'` for the fast or the smart model: «Выбирать самому» (stage 10); a pick or null turns it off. */
    chooseBrain: (choice: { fast?: BrainPick | null | 'auto'; smart?: BrainPick | null | 'auto'; backup?: BrainPick | null | 'auto'; effort?: LlmEffort; onLimit?: OnLimit }) =>
        put<BrainView>('/api/v1/brain/choice', choice),

    mcp: () => get<McpView>('/api/v1/mcp'),
    addMcpServer: (input: McpServerInput) => post<McpServer>('/api/v1/mcp/servers', input),
    importMcp: (json: string) => post<{ added: McpServer[]; problems: string[] }>('/api/v1/mcp/import', { json }),
    updateMcpServer: (id: string, input: McpServerInput) => patch<McpServer>(`/api/v1/mcp/servers/${encodeURIComponent(id)}`, input),
    removeMcpServer: (id: string) => del<void>(`/api/v1/mcp/servers/${encodeURIComponent(id)}`),
    /** `domains: true` одобряет адреса, которые окно инструмента объявляет сейчас. */
    setMcpTool: (id: string, tool: string, change: { on?: boolean; hint?: string; background?: boolean; paid?: boolean; domains?: true }) =>
        put<McpServer>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/tools/${encodeURIComponent(tool)}`, change),
    approveMcpInstructions: (id: string) => post<McpServer>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/instructions`),
    reconnectMcp: (id: string) => post<McpServer>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/reconnect`),
    loginMcp: (id: string, again = false) =>
        post<{ url?: string; done?: boolean }>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/login${again ? '?again=1' : ''}`),
    /** «Свой ключ» set or taken away at once: the server signs out and signs in again its new way. */
    setMcpOwnKey: (id: string, key: McpOwnKey) => put<McpServer>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/own-key`, key),
    removeMcpOwnKey: (id: string) => del<McpServer>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/own-key`),
    /** «Найти ещё»: a page of the open MCP Registry for these words. Only the words go there. */
    searchMcpRegistry: (search: string, cursor?: string) =>
        get<McpFindPage>(`/api/v1/mcp/registry?${new URLSearchParams({ search, ...(cursor ? { cursor } : {}) })}`),
    /** How a find's server by address lets clients in, asked before it is added. */
    probeMcp: (url: string) => post<{ auth: 'none' | 'token' | 'oauth' }>('/api/v1/mcp/registry/probe', { url }),
    completeMcpLogin: (url: string) => post<{ id: string; title: string }>('/api/v1/mcp/oauth/complete', { url }),
    tryMcpTool: (id: string, tool: string, args: Record<string, unknown>) =>
        post<{ content: string; isError: boolean; ms: number }>(`/api/v1/mcp/servers/${encodeURIComponent(id)}/tools/${encodeURIComponent(tool)}/try`, { arguments: args }),
    /** «Окна MCP-серверов» для всех серверов; выключенные закрывают все окна. */
    setMcpWindows: (on: boolean) => put<{ on: boolean }>('/api/v1/mcp/windows', { on }),
    // Окна инструментов (MCP Apps, docs/plans/mcp-apps.md): что открыть, закрыть, и что окно просит у шлюза.
    mcpWindow: (id: string, signal?: AbortSignal) => get<McpWindowView>(`/api/v1/mcp/views/${encodeURIComponent(id)}`, signal),
    closeMcpWindow: (id: string) => del<void>(`/api/v1/mcp/views/${encodeURIComponent(id)}`),
    mcpWindowCall: (id: string, name: string, args: Record<string, unknown>, confirmed: boolean) =>
        post<McpWindowCall>(`/api/v1/mcp/views/${encodeURIComponent(id)}/call`, { name, arguments: args, confirmed }),
    mcpWindowRead: (id: string, uri: string) => post<Record<string, unknown>>(`/api/v1/mcp/views/${encodeURIComponent(id)}/read`, { uri }),
    /** `touched` — человек трогал окно последние 3 секунды, `touch` — когда; `asked` — согласился на слова окна. */
    mcpWindowMessage: (id: string, body: { text: string; touched?: boolean; touch?: number; asked?: boolean }) =>
        post<McpWindowMessage>(`/api/v1/mcp/views/${encodeURIComponent(id)}/message`, body),
    mcpWindowContext: (id: string, text: string) => post<{ ok: boolean }>(`/api/v1/mcp/views/${encodeURIComponent(id)}/context`, { text }),
    mcpWindowLog: (id: string, line: { level: string; logger?: string; data: unknown }) =>
        post<{ ok: boolean }>(`/api/v1/mcp/views/${encodeURIComponent(id)}/log`, line),

    persona: () => get<PersonaInfo>('/api/v1/persona'),
    setPreset: (presetId: string) => put<PersonaInfo>('/api/v1/persona', { presetId }),
    setPersonaText: (text: string) => put<PersonaInfo>('/api/v1/persona', { text }),
    /** Правка текста выбранного персонажа: он остаётся выбранным, с пометкой «правили вручную». */
    setCharacterText: (presetId: string, text: string) => put<PersonaInfo>('/api/v1/persona', { presetId, text }),

    // Персонажи: встроенные и из пакетов, с состоянием голоса. Выбор — одно действие: характер и голос.
    characters: () => get<CharactersView>('/api/v1/characters').then(inPanelWords),
    characterLook: () => get<CharacterLook>('/api/v1/character/look'),
    // The face on top reads the character again at once (face/state.ts), not after its 10 s pause.
    chooseCharacter: (id: string, input: ChooseInput = {}) =>
        post<ChooseResult>(`/api/v1/characters/${encodeURIComponent(id)}/choose`, input).then((result) => {
            window.dispatchEvent(new Event(CHARACTER_CHOSEN));
            return result;
        }),

    // Пакеты любого вида и общий каталог. Ставит и удаляет только человек с правом на этот вид.
    packages: () => get<PackagesView>('/api/v1/packages'),
    packagesResources: () => get<PackagesResources>('/api/v1/packages/resources'),
    packageThemes: () => get<{ themes: Array<{ package: string; version: string; origin: PackageOrigin; theme: unknown }> }>('/api/v1/packages/themes'),
    packagePanelParts: () => get<{ parts: PanelPart[] }>('/api/v1/packages/panel'),
    /** Пульт плагина зовёт свой бэкенд: только функции из contributes.panel.calls. */
    callPackage: <T = unknown>(id: string, fn: string, input: unknown = {}) =>
        post<{ result: T }>(`/api/v1/packages/${encodeURIComponent(id)}/call/${encodeURIComponent(fn)}`, input).then((answer) => answer.result),
    // Долгие задачи приложений (gateway/src/tasks): ход и отмена — тому, кто пользуется приложениями.
    tasks: (app?: string) => get<{ tasks: AppTask[] }>(`/api/v1/tasks${app ? `?app=${encodeURIComponent(app)}` : ''}`),
    /** Куда можно отправить файл (capabilities/publish.rs): отправители шлюза и страницы загрузки площадок. */
    publishers: () => get<{ publishers: PublisherCard[] }>('/api/v1/publishers'),
    /** Поставщики голосов приложений (capabilities/voices.rs); ключ вставляет человек с правом подключений. */
    voiceProviders: () => get<{ providers: VoiceProviderCard[] }>('/api/v1/voice/providers'),
    setVoiceKey: (id: string, key: string) =>
        put<{ provider: VoiceProviderCard }>(`/api/v1/voice/providers/${encodeURIComponent(id)}/key`, { key }),
    removeVoiceKey: (id: string) => del<void>(`/api/v1/voice/providers/${encodeURIComponent(id)}/key`),
    checkVoiceProvider: (id: string) => post<VoiceProviderCheck>(`/api/v1/voice/providers/${encodeURIComponent(id)}/check`),
    task: (id: string) => get<AppTaskLog>(`/api/v1/tasks/${encodeURIComponent(id)}`),
    cancelTask: (id: string) => post<AppTask>(`/api/v1/tasks/${encodeURIComponent(id)}/cancel`),
    /**
     * Что человек отправил сам и куда (меню телефона, скачал, страница площадки) — в журнал отправителя: приложения
     * или шины от его имени. «Видео» — копия файла приложения в папку дома.
     */
    shared: (note: { app?: string; where: string; file?: string }) =>
        post<{ where: string; saved: string | null }>('/api/v1/publishers/shared', note),
    /** Отправить отправителем шлюза (Telegram ботом): файл приложения или папки дома (`files/…`); нажатие человека — его «да». */
    publishSend: (id: string, what: { app?: string; file: string; input?: Record<string, unknown> }) =>
        post<Record<string, unknown>>(`/api/v1/publishers/${encodeURIComponent(id)}/send`, what),
    /** Ключи движка показа к файлам (gateway/media): для себя или за приложение (`app`) — его окно, его карточка. */
    mediaLinks: (ask: MediaLinksAsk) => post<{ links: MediaLink[] }>('/api/v1/media/links', ask),
    // Шина «Связи»: связи, режимы, вопросы «да», журнал (docs/plans/bus.md). Менять — администратору дома.
    bus: () => get<BusOverview>('/api/v1/bus'),
    busQuestions: () => get<{ questions: BusQuestion[] }>('/api/v1/bus/questions'),
    busAnswer: (id: string, yes: boolean) => post<{ question: BusQuestion; yes: boolean }>(`/api/v1/bus/questions/${encodeURIComponent(id)}`, { yes }),
    busLinks: () => get<{ links: BusLink[] }>('/api/v1/bus/links'),
    busLink: (from: string, to: string, level: BusLevel) => put<{ links: BusLink[] }>('/api/v1/bus/links', { from, to, level }),
    busUnlink: (from: string, to: string) => call<{ removed: boolean; links: BusLink[] }>('DELETE', '/api/v1/bus/links', { from, to }),
    /** Режим участника (`address`) или дома (без него); `mode: null` — участнику снова режим дома. */
    busMode: (address: string | null, mode: BusMode | null) => put<{ modes: BusModes }>('/api/v1/bus/modes', { address, mode }),
    busOptions: (options: BusOptions) => put<{ options: BusOptions }>('/api/v1/bus/options', options),
    busDanger: (word: BusDangerWord) => put<{ dangers: BusDangerWord[] }>('/api/v1/bus/dangers', word),
    busJournal: (about?: string, before?: number, limit = 100) => {
        const query = new URLSearchParams();
        if (about) query.set('about', about);
        if (before != null) query.set('before', String(before));
        query.set('limit', String(limit));
        return get<{ lines: BusJournalLine[] }>(`/api/v1/bus/journal?${query}`);
    },
    busApp: (id: string) => get<BusAppView>(`/api/v1/bus/apps/${encodeURIComponent(id)}`),
    // Домашняя папка DuoWave (docs/plans/shared-folders.md): папки, подключённое, предложения, галочки.
    folders: () => get<FoldersView>('/api/v1/folders'),
    folderBrowse: (address: string, from = 0, limit = 120) =>
        get<FolderPage>(`/api/v1/folders/browse?${new URLSearchParams({ address, from: String(from), limit: String(limit) })}`),
    folderSize: (address: string) =>
        get<{ files: number; bytes: number; partial: boolean; also?: string | null }>(`/api/v1/folders/size?${new URLSearchParams({ address })}`),
    folderAttach: (path: string) => post<FolderRule>('/api/v1/folders/attach', { path }),
    folderPick: () => post<{ rule?: FolderRule; cancelled?: boolean }>('/api/v1/folders/pick'),
    folderLook: (offer: string) => post<FolderRule>(`/api/v1/folders/offers/${encodeURIComponent(offer)}/look`),
    folderSkip: (offer: string) => post<{ skipped: string }>(`/api/v1/folders/offers/${encodeURIComponent(offer)}/skip`),
    folderDetach: (name: string) => del<{ detached: string }>(`/api/v1/folders/attached/${encodeURIComponent(name)}`),
    folderRule: (address: string, change: Partial<Pick<FolderRule, 'roles' | 'write' | 'model' | 'speak' | 'remote' | 'remember'>>) =>
        put<FolderRule>('/api/v1/folders/rules', { address, ...change }),
    folderReveal: (address: string) => post<{ shown: string }>('/api/v1/folders/reveal', { address }),
    // Окна на экране компьютера (gateway/src/screen): страница окна читает своё и шлёт свои нажатия.
    screen: () => get<ScreenView>('/api/v1/screen'),
    screenAct: (id: string, action: ScreenAction) => post<{ windows: ScreenWindow[] }>(`/api/v1/screen/${encodeURIComponent(id)}`, { action }),
    // Desk widgets on the screen (float/): always this computer's own gateway, past the pass — the screen is its own.
    floats: () => ownCall<FloatsView>('GET', '/api/v1/screen/floats'),
    floatPin: (widget: string, title: string, size?: WidgetSize) =>
        ownCall<FloatsView>('POST', '/api/v1/screen/floats', { action: 'pin', widget, title, via: VIA ?? undefined, size }),
    floatUnpin: (id: string) => ownCall<FloatsView>('POST', '/api/v1/screen/floats', { action: 'unpin', id }),
    floatSet: (id: string, change: { layer?: FloatWidget['layer']; locked?: boolean }) =>
        ownCall<FloatsView>('POST', '/api/v1/screen/floats', { action: 'set', id, ...change }),
    /** A widget's «···» or right click on the screen: the DuoWave app opens the system's menu at its window. */
    floatMenu: (id: string) => ownCall<FloatsView>('POST', '/api/v1/screen/floats', { action: 'menu', id }),
    /** A widget on the screen opens a place of the panel in the app's main window. */
    floatGo: (place: string) => ownCall<FloatsView>('POST', '/api/v1/screen/floats', { action: 'go', place }),
    // The computer's own player (skills/media/here.rs): its page reads what to play and tells what happened.
    herePlayer: () => get<HerePlayerView>('/api/v1/player/here'),
    herePlayerWord: (playId: string, event: HerePlayerWord) => post<HerePlayerView>('/api/v1/player/here', { playId, event }),
    /** Письмо от лица своего приложения (кнопка карточки, окошко): за того, кто вошёл, не больше. */
    busCall: <T = unknown>(from: string, to: string, handle: string, input: unknown = {}) =>
        post<{ result: T }>('/api/v1/bus/call', { from, to, handle, input }).then((answer) => answer.result),
    /** «Сделать свою копию»: id копии — my-<id>, если не задан. */
    forkPackage: (id: string, newId?: string) => post<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/fork`, newId ? { id: newId } : {}),
    reloadPackage: (id: string) => post<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/reload`),
    /** Назад к прошлой версии: новейшая уходит. */
    rollbackPackage: (id: string) => post<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/rollback`),
    workshop: (signal?: AbortSignal) => get<WorkshopView>('/api/v1/workshop', signal),
    /** Что сейчас делает агент мастерской: черновики в работе и законченные за последние полторы минуты (плашка «Делаю виджет»). */
    workshopActivity: (signal?: AbortSignal) => get<AgentActivity>('/api/v1/workshop/activity', signal),
    /** Ход работы агента над черновиком: шаги после `after` (их seq); 0 — все, что хранятся. */
    draftActivity: (id: string, after = 0) =>
        get<AgentLog>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/activity${after > 0 ? `?after=${after}` : ''}`),
    /** «Остановить»: работа агента над черновиком кончается сейчас — начата ли она голосом или в пульте. */
    stopDraftAgent: (id: string) => post<{ stopped: boolean }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/stop`),
    /** «Сделай…» — одна дорога с колонкой: черновик своего лица, карточка, агент в фоне. Не просьба «сделай…» — 422; `draft` — переделать его. */
    makeDraft: (words: string, draft?: string) => post<MadeDraft>('/api/v1/workshop/make', { words, draft }),
    /** Работы разговора (docs/plans/audio-interface.md): устройства (`computer` — этот компьютер), новые первыми. */
    works: (device?: string) => get<WorkView[]>(`/api/v1/works${device ? `?device=${encodeURIComponent(device)}` : ''}`),
    /** Одна работа со всем, что к ней сейчас: группа, ход, модель, расход. */
    work: (id: string, signal?: AbortSignal) => get<WorkView>(`/api/v1/works/${encodeURIComponent(id)}`, signal),
    /** «Что было»: a course's events by time (`after` pages on). */
    course: (id: string, after?: number, signal?: AbortSignal) =>
        get<CourseView>(`/api/v1/courses/${encodeURIComponent(id)}${after ? `?after=${after}` : ''}`, signal),
    /** The course of a work or a request, the steps of a task's own runs (`after` pages on), a folder's last events. */
    courseOf: (of: { work?: string; request?: string; task?: string; after?: number; folder?: string }, signal?: AbortSignal) =>
        get<CourseView>(`/api/v1/courses?${new URLSearchParams(Object.entries(of).flatMap(([name, value]) => (value ? [[name, String(value)]] : [])))}`, signal),
    /** «Ждёт вас»: работы, чей вопрос ждёт человека. */
    waitingWorks: () => get<WorkView[]>('/api/v1/works?waiting=1'),
    /** Компьютер договорил строку итога работы: открывается её вопрос — пульт слушает ответ. */
    workSaid: (id: string) => post<WorkView>(`/api/v1/works/${encodeURIComponent(id)}/said`),
    /** Слова работе вдогонку (или новая версия готовой вещи): что сказать в ответ. */
    workNotes: (id: string, text: string) => post<{ said: string }>(`/api/v1/works/${encodeURIComponent(id)}/notes`, { text }),
    /** Действие с работой: как идёт, подробнее, примерить, на стол, в черновики, остановить. */
    workDo: (id: string, action: 'status' | 'details' | 'show' | 'desk' | 'park' | 'stop' | 'continue' | 'resume') =>
        post<{ said: string }>(`/api/v1/works/${encodeURIComponent(id)}/do`, { action }),
    /** «Работы»: работы групп (через запятую: going, queued, asking, recent; без групп — все), с группой и причиной. */
    worksIn: (groups: WorkGroup[], signal?: AbortSignal, thread?: string) => {
        const query = new URLSearchParams();
        if (groups.length) query.set('group', groups.join(','));
        if (thread) query.set('thread', thread);
        const text = query.toString().replace(/%2C/g, ',');
        return get<WorkView[]>(`/api/v1/works${text ? `?${text}` : ''}`, signal);
    },
    /** Ответ на вопрос работы кнопкой — тот же, что голосом. Ничего не спрашивает — 409. */
    workAnswer: (id: string, answer: WorkAnswer, q?: string) =>
        post<{ said: string }>(`/api/v1/works/${encodeURIComponent(id)}/do`, { action: 'answer', answer, q }),
    /** «Передать…»: кому можно передать работу сейчас. */
    workTakers: (id: string, signal?: AbortSignal) => get<{ takers: WorkTaker[] }>(`/api/v1/works/${encodeURIComponent(id)}/hand`, signal),
    /** Передать работу системе или агенту: новая работа получает задачу и что уже сделано, эта останавливается. */
    workHand: (id: string, to: string, cloud?: boolean) => post<WorkHanded>(`/api/v1/works/${encodeURIComponent(id)}/hand`, { to, cloud }),
    /** Ответ на вопрос системы выбором (номер варианта) или словами. */
    /** One request of the journal (docs/plans/landing-chat-tasks.md, «Шаги ответа»): its steps, who and how long. */
    request: (id: string, signal?: AbortSignal) => get<RequestView>(`/api/v1/requests/${encodeURIComponent(id)}`, signal),
    /** «Сохранить в Документы» of a file a work made: a copy goes to Documents, `saved` is its path there. */
    workKeepFile: (id: string, file: string) =>
        post<{ said: string; saved: string; name?: string }>(`/api/v1/works/${encodeURIComponent(id)}/do`, { action: 'keep-file', file }),
    workReply: (id: string, reply: { choice: number } | { text: string }, q?: string) =>
        post<{ said: string }>(`/api/v1/works/${encodeURIComponent(id)}/do`, { action: 'answer', answer: 'choice' in reply ? 'choice' : 'free', ...reply, q }),
    /** Наборы моделей для работ: все, свои и набор дома. */
    workSets: (signal?: AbortSignal) => get<SetsView>('/api/v1/work-sets', signal),
    setWorkSets: (sets: { default?: string; own: ModelSet[] }) => put<SetsView>('/api/v1/work-sets', sets),
    /**
     * «Расход» (docs/plans/router-and-works.md, этап 6б): итоги суточных строк по `by` за дни `from`–`to`
     * (`ГГГГ-ММ-ДД`, по UTC, оба включены). Только администратору.
     */
    routerStats: (by: string[], from?: string, to?: string, signal?: AbortSignal) => {
        const query = new URLSearchParams();
        if (by.length) query.set('by', by.join(','));
        if (from) query.set('from', from);
        if (to) query.set('to', to);
        return get<RouterStats>(`/api/v1/router/stats?${query}`, signal);
    },
    /** Сделки роутера, новые первыми: с `from` (мс шлюза или день), на месте `seat`; до 500. Только администратору. */
    routerDeals: (query: { from?: string; seat?: string; limit?: number }, signal?: AbortSignal) => {
        const params = new URLSearchParams();
        if (query.from) params.set('from', query.from);
        if (query.seat) params.set('seat', query.seat);
        if (query.limit) params.set('limit', String(query.limit));
        return get<{ deals: ModelDeal[] }>(`/api/v1/router/deals?${params}`, signal);
    },
    /** Цена модели сейчас: какая, вписана ли руками и что вернётся без вписанной. */
    modelPrice: (provider: string, model: string) =>
        get<PriceNow>(`/api/v1/router/prices/${encodeURIComponent(provider)}/${model.split('/').map(encodeURIComponent).join('/')}`),
    /** Вписать цену модели руками; null — убрать вписанную (снова считается цена провайдера или снимка). */
    writePrice: (provider: string, model: string, price: PriceWrite | null) =>
        put<PriceNow>(`/api/v1/router/prices/${encodeURIComponent(provider)}/${model.split('/').map(encodeURIComponent).join('/')}`, price ?? {}),
    /** The router's deals of every run of a work's task, the newest first. The admin's. */
    workDeals: (id: string, signal?: AbortSignal) => get<{ deals: ModelDeal[] }>(`/api/v1/works/${encodeURIComponent(id)}/deals?whole=1`, signal),
    /** Рабочие папки (этап 3 роутера): с веткой, выбранной сейчас. Только администратору. */
    workFolders: (signal?: AbortSignal) => get<{ folders: WorkFolderView[] }>('/api/v1/work-folders', signal),
    addWorkFolder: (folder: WorkFolderInput) => post<WorkFolderView>('/api/v1/work-folders', folder),
    updateWorkFolder: (id: string, folder: WorkFolderInput) => put<WorkFolderView>(`/api/v1/work-folders/${encodeURIComponent(id)}`, folder),
    removeWorkFolder: (id: string) => del<{ ok: boolean }>(`/api/v1/work-folders/${encodeURIComponent(id)}`),
    /** «Новая работа» в папке: сразу или в очереди — одна работа в папках за раз. */
    /** `way`: как делать (этап 6) — `review` с проверкой, `plan` с планом; нет — сразу. */
    /** «Поручить задачу» with a work folder: the words stand in `thread`, none is the general chat; `agent`, `set` and `way` are the folder's own unless given. */
    startFolderWork: (folder: string, work: { task: string; thread?: string; agent?: string; set?: string; way?: WorkWay }) =>
        post<{ said: string; work: WorkView }>(`/api/v1/work-folders/${encodeURIComponent(folder)}/start`, work),
    /** Агенты: Claude Code и поставленные карточки — найден ли, версия, вошёл ли. */
    harnesses: (signal?: AbortSignal) => get<{ harnesses: HarnessView[] }>('/api/v1/harnesses', signal),
    /** DuoWave's plugin for a program whose sessions a person begins by hand: written anew, with its commands. */
    sessionPlugin: (id: string) => get<SessionPluginView>(`/api/v1/work-systems/${encodeURIComponent(id)}/plugin`),
    /** Поставить или убрать плагин: шлюз выполняет обе команды сам (решение 12 плана onboarding-computer). */
    /** `move`: another DuoWave's plugin goes and this one's comes in its place. */
    sessionPluginRun: (id: string, action: 'install' | 'remove' | 'update' | 'move') =>
        post<{ done: boolean; output?: string }>(`/api/v1/work-systems/${encodeURIComponent(id)}/plugin/${action}`),
    /** Системы работ: наша, Claude Code в терминале, bb, T3 Code и системы карточек. */
    workSystems: (signal?: AbortSignal) => get<{ systems: WorkSystemView[] }>('/api/v1/work-systems', signal),
    workSystemsSetup: (signal?: AbortSignal) => get<WorkSystemsSetup>('/api/v1/work-systems/setup', signal),
    setWorkSystemsSetup: (setup: WorkSystemsSetup) => put<WorkSystemsSetup>('/api/v1/work-systems/setup', setup),
    assignWorkSystem: (id: string, mode: AssignMode) =>
        put<WorkSystemsSetup>(`/api/v1/work-systems/${encodeURIComponent(id)}/assign`, { mode }),
    /** «Открыть вход»: the agent's own sign-in in a terminal of the home's computer. The person signs in there. */
    signinNow: (id: string, signal?: AbortSignal) => get<SigninNow>(`/api/v1/harnesses/${encodeURIComponent(id)}/signin`, signal),
    openSignin: (id: string) => post<{ opened: boolean }>(`/api/v1/harnesses/${encodeURIComponent(id)}/signin`),
    setClaudeCode: (change: ClaudeCodeChange) => put<HarnessView>('/api/v1/harnesses/claude-code', change),
    /** Где программа агента карточки; пусто — искать по имени. */
    setAgentPath: (id: string, path: string) => put<HarnessView>(`/api/v1/harnesses/${encodeURIComponent(id)}`, { path }),
    /** Работа в папке у помощника и её запуски. */
    workRuns: (id: string, signal?: AbortSignal) => get<{ work: FolderWorkView; runs: FolderRun[] }>(`/api/v1/works/${encodeURIComponent(id)}/runs`, signal),
    /** Журнал запуска общими шагами с места `after`; «только ошибки» и поиск. */
    workLog: (id: string, n: number, query: { after?: number; trouble?: boolean; find?: string }, signal?: AbortSignal) => {
        const params = new URLSearchParams();
        if (query.after) params.set('after', String(query.after));
        if (query.trouble) params.set('trouble', '1');
        if (query.find) params.set('find', query.find);
        return get<RunLogView>(`/api/v1/works/${encodeURIComponent(id)}/runs/${n}/log?${params}`, signal);
    },
    /** Что сейчас знает «Мозг» на устройстве (блок «Сейчас»): пусто, когда ничего не происходит. */
    talkNow: (device?: string) => get<{ device: string; text: string }>(`/api/v1/talk/now${device ? `?device=${encodeURIComponent(device)}` : ''}`),
    /** «В черновики»: черновик уходит со стола и ждёт в мастерской. */
    parkDraft: (id: string) => post<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/park`),
    /** Стол человека на шлюзе для роли пульта (gateway/src/panel/desk.rs); `layout: null` — пульт раскладывает стартовый. */
    desk: <T>(key: DeskKey) => get<KeptDesk<T>>(deskPath(key)),
    /** Стол целиком; до 64 КБ. Ключу API стола не положено — 403; проекта, которого не видно, — 404. */
    saveDesk: (key: DeskKey, layout: unknown, why?: DeskWhy | null) => put<{ at: string }>(deskPath(key, why), layout),
    /** Pin an agent's card on a desk: the gateway keeps it and adds `pinned.<id>` to that desk's layout. */
    pinDeskCard: (input: PinCardInput) => post<{ id: string; key: string }>('/api/v1/desk/cards', input),
    /** A pinned card as it is now: 404 once it is gone. */
    deskCard: (id: string) => get<PinnedCardView>(`/api/v1/desk/cards/${encodeURIComponent(id)}`),
    /** «Убрать со стола» of a pinned card: the gateway forgets it. */
    removeDeskCard: (id: string) => del<void>(`/api/v1/desk/cards/${encodeURIComponent(id)}`),
    /** «Расставить заново» с нуля: хранимого стола больше нет. */
    resetDesk: (key: DeskKey, why?: DeskWhy | null) => del<void>(deskPath(key, why)),
    /** «Что ушло из дома» this month: of a project (`thread`), else of the whole home. */
    routerPlaces: (thread?: string, signal?: AbortSignal) =>
        get<RouterPlaces>(`/api/v1/router/places${thread ? `?thread=${encodeURIComponent(thread)}` : ''}`, signal),
    /** Что пульт помнит о человеке (docs/plans/menu-scheme.md): место в «Папках», слой разработчика. */
    panelMemory: () => get<{ state: Record<string, unknown>; at: string | null }>('/api/v1/panel/state'),
    /** Дописать ключи; `null` — забыть ключ. */
    rememberPanel: (changes: Record<string, unknown>, keepalive = false) =>
        call<{ state: Record<string, unknown>; at: string }>('PATCH', '/api/v1/panel/state', changes, undefined, keepalive),
    createDraft: (body: { id?: string; kind?: 'plugin' | 'quiz' | 'theme' | 'widget'; title?: string; openapi?: string }) => post<DraftView>('/api/v1/workshop/drafts', body),
    /** Адрес части пульта черновика — показать виджет до установки (docs/plans/desk.md, этап 5). */
    draftPreview: (id: string) => post<{ module?: string | null; styles?: string | null; window?: string | null }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/preview`),
    /** «Открыть в мастерской»: черновик, а нет его — из своего поставленного пакета. */
    openDraft: (id: string) => post<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/open`),
    workshopDraft: (id: string) => get<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}`),
    deleteDraft: (id: string) => del<unknown>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}`),
    readDraftFile: (id: string, path: string) =>
        get<{ path: string; content: string }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/files/${path.split('/').map(encodeURIComponent).join('/')}`),
    writeDraftFile: (id: string, path: string, content: string) =>
        put<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/files/${path.split('/').map(encodeURIComponent).join('/')}`, { content }),
    deleteDraftFile: (id: string, path: string) =>
        del<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/files/${path.split('/').map(encodeURIComponent).join('/')}`),
    checkDraft: (id: string) => post<CheckReport>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/check`),
    /** `example` — на примере черновика (examples.json), без сети; `settings` — только обычные настройки, личные шлюз отклоняет. */
    runDraft: (id: string, fn: string, input: unknown, trying?: DraftTrying) =>
        post<RunReport>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/run`, { function: fn, input, ...trying }),
    tryDraftPhrase: (id: string, text: string, trying?: DraftTrying) =>
        post<PhraseReport>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/phrase`, { text, ...trying }),
    draftJournal: (id: string) => get<{ lines: JournalLine[] }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/journal`),
    /** `settings` — что вписали в «Примерке», обычное и личное: шлюз сверяет с манифестом и пишет до первого запуска. */
    installDraft: (id: string, approve: boolean, settings?: Record<string, unknown>) =>
        post<InstallReport>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/install`, { approve, settings: settings ?? {} }),
    installPlan: (id: string) => get<InstallPlan>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/install`),
    startTrial: (id: string, approve: boolean, minutes = 10) => post<InstallReport>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/trial`, { approve, minutes }),
    endTrial: (id: string, keep: boolean) => del<{ message: string; draft?: DraftView | null }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/trial${keep ? '?keep=true' : ''}`),
    workshopAgent: () => get<WorkshopAgentModel>('/api/v1/workshop/agent'),
    setWorkshopAgent: (choice: BrainPick | null) => put<WorkshopAgentModel>('/api/v1/workshop/agent', { choice }),
    setPackageSettings: (id: string, values: Record<string, unknown>) => put<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/settings`, values),
    /** Обновлять ли тексты приложения самим (`PackageView.content`). */
    setPackageTexts: (id: string, auto: boolean) => put<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/content`, { auto }),
    packageSchedule: (id: string) => get<ScheduleView>(`/api/v1/packages/${encodeURIComponent(id)}/schedule`),
    runScheduleJob: (id: string, job: string) => post<{ outcome: string }>(`/api/v1/packages/${encodeURIComponent(id)}/schedule/${encodeURIComponent(job)}/run`),
    pauseScheduleJob: (id: string, job: string, paused: boolean) => put<ScheduleView>(`/api/v1/packages/${encodeURIComponent(id)}/schedule/${encodeURIComponent(job)}`, { paused }),
    removeScheduleJob: (id: string, job: string) => del<ScheduleView>(`/api/v1/packages/${encodeURIComponent(id)}/schedule/${encodeURIComponent(job)}`),
    schedulesSwitch: () => get<SchedulesSwitch>('/api/v1/packages/schedules'),
    setSchedulesSwitch: (on: boolean) => put<SchedulesSwitch>('/api/v1/packages/schedules', { on }),
    laterCommands: () => get<LaterCommandView[]>('/api/v1/later'),
    /** «Расписание» as one list (docs/plans/always-on.md, section 13). */
    clockSchedule: (signal?: AbortSignal, thread?: string) =>
        get<ClockSchedule>(`/api/v1/clock/timers${thread ? `?thread=${encodeURIComponent(thread)}` : ''}`, signal),
    switchClockTimer: (id: string, on: boolean) => post<ClockTimerView>(`/api/v1/clock/timers/${encodeURIComponent(id)}`, { on }),
    removeClockTimer: (id: string) => del<boolean>(`/api/v1/clock/timers/${encodeURIComponent(id)}`),
    /** «Запустить сейчас»: the line runs at once, as at its time (a watch, a regular task, a once). */
    runClockTimer: (id: string) => post<boolean>(`/api/v1/clock/timers/${encodeURIComponent(id)}/run`),
    takeClockOffer: (id: string) => post<ClockTimerView>(`/api/v1/clock/offers/${encodeURIComponent(id)}`),
    packageFiles: (id: string) => get<PluginFilesView>(`/api/v1/packages/${encodeURIComponent(id)}/files`),
    pluginFilesSummary: () => get<PluginFilesSummary>('/api/v1/packages/files'),
    midi: () => get<MidiView>('/api/v1/midi'),
    /**
     * Билет канала нот. В окне колонки на компьютере (`?via=`) — у шлюза этого компьютера, мимо прохода: сокет нот
     * открывается у него же (`location.host`, sdk/midi.ts), а можно ли приложению слушать, он спросит у колонки сам.
     */
    midiTicket: (pkg: string) =>
        VIA
            ? ownCall<{ ticket: string; expiresIn: number }>('POST', '/api/v1/midi/ticket', { package: pkg, station: VIA })
            : post<{ ticket: string; expiresIn: number }>('/api/v1/midi/ticket', { package: pkg }),
    /** Файл `.mid` — дорожки с мелодиями; шлюз его не хранит. */
    midiRead: (file: Blob) =>
        fetch(gw('/api/v1/midi/read'), {
            method: 'POST',
            headers: { ...authHeaders(), 'Content-Type': 'audio/midi' },
            body: file,
        }).then(async (response) => {
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            return ((await response.json()) as { message: MidiSongView }).message;
        }),
    historyRoom: () => get<HistoryRoom>('/api/v1/history'),
    setHistorySettings: (settings: { place?: HistoryPlace; budgetMb?: number; days?: number; steps?: number }) => put<HistoryRoom>('/api/v1/history/settings', settings),
    cleanHistory: () => post<{ records: number; objects: number; bytesBefore: number; bytesAfter: number }>('/api/v1/history/clean'),
    packageHistory: (id: string, before?: string) =>
        get<HistoryFeed>(`/api/v1/packages/${encodeURIComponent(id)}/history${before ? `?before=${encodeURIComponent(before)}` : ''}`),
    compareHistory: (id: string, from: string, to?: string) =>
        get<HistoryComparison>(`/api/v1/packages/${encodeURIComponent(id)}/history/compare?from=${encodeURIComponent(from)}${to ? `&to=${encodeURIComponent(to)}` : ''}`),
    restorePlan: (id: string, record: string, what: RestoreWhat) =>
        get<RestorePlan>(`/api/v1/packages/${encodeURIComponent(id)}/restore?record=${encodeURIComponent(record)}&what=${encodeURIComponent(what)}`),
    restorePackage: (id: string, record: string, what: RestoreWhat, approve = false) =>
        post<RestoreReport>(`/api/v1/packages/${encodeURIComponent(id)}/restore`, { record, what, approve }),
    restoreDraft: (id: string, record: string) => post<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/restore`, { record }),
    mergeDraft: (id: string, record: string, agent = false, asked?: string) =>
        post<MergeReport>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/merge`, { record, agent, asked }),
    draftMerge: (id: string) => get<{ merge: MergeState | null }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/merge`),
    answerMerge: (id: string, choice: string) => post<{ answered: boolean }>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/merge/answer`, { choice }),
    cancelMerge: (id: string) => del<DraftView>(`/api/v1/workshop/drafts/${encodeURIComponent(id)}/merge`),
    cancelLaterCommand: (id: string) => del<boolean>(`/api/v1/later/${encodeURIComponent(id)}`),
    enablePackage: (id: string) => post<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/enable`),
    disablePackage: (id: string) => post<PackageView>(`/api/v1/packages/${encodeURIComponent(id)}/disable`),
    packagesCatalog: (refresh = false) => get<CatalogView>(`/api/v1/packages/catalog${refresh ? '?refresh=1' : ''}`),
    /** Выключатель «Не загружать каталог» (настройка packages_catalog). */
    setPackagesCatalog: (enabled: boolean) => put<CatalogView>('/api/v1/packages/catalog', { enabled }),
    /** Скрытая возможность разработчика «Показывать скрытые пакеты» (настройка packages.show_hidden). */
    setShowHiddenPackages: (showHidden: boolean) => put<CatalogView>('/api/v1/packages/catalog', { showHidden }),
    /** Свой источник пакетов по ссылке — после предупреждения (только администратор). */
    addPackageSource: (url: string) => post<CatalogView>('/api/v1/packages/sources', { url, understood: true }),
    removePackageSource: (url: string) => call<CatalogView>('DELETE', '/api/v1/packages/sources', { url }),
    /**
     * Из каталога; `on` — из магазина: приложение или плагин сразу и включается; `rights` — права одобрены вместе с
     * установкой (пульт спросил один раз): шлюз даёт их до первого запуска. Шлюз постарше поля пропустит. Вне дома
     * шлюз права не даёт и отвечает `rightsLater: true`: их спросят при первом запуске, ответить можно дома.
     */
    installPackage: (id: string, version?: string, on = false, rights = false) =>
        post<InstalledPackage>(`/api/v1/packages/${encodeURIComponent(id)}/install`, {
            ...(version ? { version } : {}),
            ...(on ? { on } : {}),
            ...(rights ? { rights } : {}),
        }),
    /** `rights`: the person saw what the new version asks for besides, in words, and pressed «Обновить» there. */
    updatePackage: (id: string, rights = false) => post<InstalledPackage>(`/api/v1/packages/${encodeURIComponent(id)}/update`, { rights }),
    /** Удалить пакет; у карточки агента шлюз говорит, из каких рабочих папок он ушёл (`said`). */
    removePackage: (id: string) => del<{ deleted?: boolean; said?: string }>(`/api/v1/packages/${encodeURIComponent(id)}`),
    // Память персонажей: окно «Память», виджет, строка «Запомнено» под ответом.
    memory: (signal?: AbortSignal) => get<MemoryOverview>('/api/v1/memory', signal),
    setMemoryState: (change: { enabled?: boolean; inPassing?: boolean }) => put<MemoryState>('/api/v1/memory/state', change),
    pauseMemory: (span: MemoryPause) =>
        post<MemoryState>('/api/v1/memory/pause', { span, timezone: Intl.DateTimeFormat().resolvedOptions().timeZone }),
    resumeMemory: () => del<MemoryState>('/api/v1/memory/pause'),
    memoryEntities: (signal?: AbortSignal) => get<MemoryEntityItem[]>('/api/v1/memory/entities', signal),
    memoryEntity: (id: string, signal?: AbortSignal) => get<MemoryEntityCard>(`/api/v1/memory/entities/${encodeURIComponent(id)}`, signal),
    addMemoryEntity: (kind: MemoryEntityKind, name: string) => post<MemoryEntity>('/api/v1/memory/entities', { kind, name }),
    updateMemoryEntity: (id: string, change: { name?: string; aliases?: string[] }) =>
        patch<MemoryEntity>(`/api/v1/memory/entities/${encodeURIComponent(id)}`, change),
    mergeMemoryEntity: (id: string, into: string) => post<MemoryEntity>(`/api/v1/memory/entities/${encodeURIComponent(id)}/merge`, { into }),
    deleteMemoryEntity: (id: string) => del<{ done: boolean }>(`/api/v1/memory/entities/${encodeURIComponent(id)}`),
    addMemoryFact: (subjectId: string, text: string, pinned = false) => post<MemoryFact>('/api/v1/memory/facts', { subjectId, text, pinned }),
    /** «Пожелания» (docs/plans/always-on.md, section 9): the home's wishes and the caller's own, the newest first. */
    memoryWishes: (signal?: AbortSignal) => get<MemoryFact[]>('/api/v1/memory/wishes', signal),
    addMemoryWish: (text: string) => post<MemoryFact>('/api/v1/memory/wishes', { text }),
    updateMemoryFact: (id: string, change: { text?: string; pinned?: boolean }) =>
        patch<MemoryFact>(`/api/v1/memory/facts/${encodeURIComponent(id)}`, change),
    closeMemoryFact: (id: string, reason?: string) => post<{ done: boolean }>(`/api/v1/memory/facts/${encodeURIComponent(id)}/close`, reason ? { reason } : {}),
    reopenMemoryFact: (id: string) => post<{ done: boolean }>(`/api/v1/memory/facts/${encodeURIComponent(id)}/reopen`),
    eraseMemoryFact: (id: string) => del<{ done: boolean }>(`/api/v1/memory/facts/${encodeURIComponent(id)}`),
    memoryChanges: (limit = 50, signal?: AbortSignal) => get<MemoryChange[]>(`/api/v1/memory/changes?limit=${limit}`, signal),
    undoMemoryChange: (id: string) => post<{ done: boolean }>(`/api/v1/memory/changes/${encodeURIComponent(id)}/undo`),
    reflection: (signal?: AbortSignal) => get<ReflectionView>('/api/v1/memory/reflection', signal),
    setReflection: (change: Partial<Pick<ReflectionView, 'enabled' | 'order' | 'day' | 'model'>>) =>
        put<ReflectionView>('/api/v1/memory/reflection', change),
    // Сон: ночная работа шлюза по частям; первая часть — рефлексия.
    sleep: (signal?: AbortSignal) => get<SleepView>('/api/v1/sleep', signal),
    setSleepTime: (time: string) => put<SleepView>('/api/v1/sleep', { time }),
    runSleep: () => post<{ id: string }>('/api/v1/sleep/run'),
    sleepRuns: (limit = 30, signal?: AbortSignal) => get<SleepRun[]>(`/api/v1/sleep/runs?limit=${limit}`, signal),
    sleepRun: (id: string, signal?: AbortSignal) => get<SleepRunDetail>(`/api/v1/sleep/runs/${encodeURIComponent(id)}`, signal),
    rollBackSleepRun: (id: string) => post<SleepRun>(`/api/v1/sleep/runs/${encodeURIComponent(id)}/rollback`),
    /** A part's own switch: `work_lessons` («Уроки работ»), `sense_lessons` («Чутьё учится»). */
    setSleepPart: (id: string, enabled: boolean) => put<SleepView>('/api/v1/sleep', { parts: { [id]: enabled } }),
    /** «Настройки → Чутьё»: what the night's «Чутьё учится» found, waiting and in use, the thresholds, the last week. */
    senseLessons: (signal?: AbortSignal) => get<SenseLessonsView>('/api/v1/sense/lessons', signal),
    /** The night's part, and «Применять самой». */
    setSenseLessons: (change: { on?: boolean; apply?: boolean }) => put<SenseLessonsView>('/api/v1/sense/lessons', change),
    /** «Принять», «Отклонить»: the ones named, all that wait when none is; «Убрать»: the ones named. */
    reviewSenseLessons: (review: 'accept' | 'reject' | 'remove', ids: string[] = []) =>
        post<SenseLessonsView>(`/api/v1/sense/lessons/${review}`, { ids }),
    /** «Вернуть как было»: all that is in use goes; «Чутьё» asks as the code says. */
    resetSenseLessons: () => post<SenseLessonsView>('/api/v1/sense/lessons/reset'),
    /** «Верно»: a guessed record becomes a person's word. */
    confirmMemoryFact: (id: string) => post<MemoryFact>(`/api/v1/memory/facts/${encodeURIComponent(id)}/confirm`),
    /** Lessons of work folders: of one folder or all, in one review state or any current one. */
    memoryLessons: (query: { folder?: string; review?: LessonReview } = {}, signal?: AbortSignal) => {
        const params = new URLSearchParams();
        if (query.folder) params.set('folder', query.folder);
        if (query.review) params.set('review', query.review);
        const tail = params.toString();
        return get<Lesson[]>(`/api/v1/memory/lessons${tail ? `?${tail}` : ''}`, signal);
    },
    /** «Записать урок»: a person's lesson, approved at once; no kind: guessed from the words. */
    addMemoryLesson: (folder: string, text: string, kind?: LessonKind) =>
        post<Lesson>('/api/v1/memory/lessons', kind ? { folder, text, kind } : { folder, text }),
    /** «Принять», «Отклонить». */
    reviewMemoryLesson: (id: string, review: LessonReview) => put<Lesson>(`/api/v1/memory/lessons/${encodeURIComponent(id)}`, { review }),
    /** A lesson that no longer holds. */
    closeMemoryLesson: (id: string) => del<{ done: boolean }>(`/api/v1/memory/lessons/${encodeURIComponent(id)}`),
    /**
     * Файл шлюза с ключом входа (картинка, фраза-пробник): адреса /api/… и /media/… — как их прислал шлюз. Чужой адрес
     * не запрашивается: ключ входа уходит только своему шлюзу.
     */
    media: (url: string) =>
        url.startsWith('/') && !url.startsWith('//') ? fetchAudio(url) : Promise.reject(new ApiError(400, tr.common.notFromGateway)),
};

/** Адрес шлюза колонки через проход помощника: картинка или звук её каталога (`/station/<колонка>/…`). */
export function stationPath(station: string, path: string): string {
    return `/station/${encodeURIComponent(station)}${path}`;
}

/**
 * Вызовы установки пакета — у своего шлюза или, на компьютере-помощнике, у центра дома через проход (проверка начисто
 * 18.11, п. 42): персонаж из приглашения ставится у центра, а Турбо берёт его у центра сам (п. 40–41). Страница
 * приложения (apppage/model.ts), её установка (magicplace/plan.ts) и приглашение первых шагов (screens/onb/invite.tsx)
 * зовут только эти; остальное — свой шлюз.
 */
export function installApi(station?: string | null) {
    if (!station) return { ...api, mediaPath: (path: string) => path };
    const at = <T>(method: string, path: string, body?: unknown) => stationCall<T>(station, method, path, body);
    return {
        ...api,
        mediaPath: (path: string) => (path.startsWith('/') && !path.startsWith('//') ? stationPath(station, path) : path),
        characters: () => at<CharactersView>('GET', '/api/v1/characters').then(inPanelWords),
        chooseCharacter: (id: string, input: ChooseInput = {}) => at<ChooseResult>('POST', `/api/v1/characters/${encodeURIComponent(id)}/choose`, input),
        packages: () => at<PackagesView>('GET', '/api/v1/packages'),
        packagesResources: () => at<PackagesResources>('GET', '/api/v1/packages/resources'),
        enablePackage: (id: string) => at<PackageView>('POST', `/api/v1/packages/${encodeURIComponent(id)}/enable`),
        disablePackage: (id: string) => at<PackageView>('POST', `/api/v1/packages/${encodeURIComponent(id)}/disable`),
        updatePackage: (id: string, rights = false) => at<InstalledPackage>('POST', `/api/v1/packages/${encodeURIComponent(id)}/update`, { rights }),
        removePackage: (id: string) => at<{ deleted?: boolean; said?: string }>('DELETE', `/api/v1/packages/${encodeURIComponent(id)}`),
        setPackageTexts: (id: string, auto: boolean) => at<PackageView>('PUT', `/api/v1/packages/${encodeURIComponent(id)}/content`, { auto }),
        packagesCatalog: (refresh = false) => at<CatalogView>('GET', `/api/v1/packages/catalog${refresh ? '?refresh=1' : ''}`),
        // Колонка не на связи — проход помощника не отказывает, а кладёт правку в очередь дома (202, «дойдёт до центра»)
        // и отправит её сам (п. 58): это не «добавлено» — `{ queued: true }`, и повторять самим не надо.
        addPackageSource: async (url: string): Promise<CatalogView | { queued: true }> => {
            const response = await fetch(stationPath(station, '/api/v1/packages/sources'), {
                method: 'POST',
                headers: { Accept: 'application/json', 'Content-Type': 'application/json', ...authHeaders() },
                body: JSON.stringify({ url, understood: true }),
            });
            if (!response.ok) throw new ApiError(response.status, await response.text().catch(() => ''));
            if (response.status === 202) return { queued: true };
            return ((await response.json()) as { message: CatalogView }).message;
        },
        installPackage: (id: string, version?: string, on = false, rights = false) =>
            at<InstalledPackage>('POST', `/api/v1/packages/${encodeURIComponent(id)}/install`, {
                ...(version ? { version } : {}),
                ...(on ? { on } : {}),
                ...(rights ? { rights } : {}),
            }),
        homeVoice: () => at<HomeVoice>('GET', '/api/v1/models/home-voice'),
        setHomeVoice: (voice: HomeVoice['chosen']) => at<HomeVoice>('POST', '/api/v1/models/home-voice', { voice }),
        homeVoicePlan: (of: { character?: string; package?: string }) =>
            at<HomeVoicePlan>('GET', `/api/v1/home/voice?${new URLSearchParams(of.character ? { character: of.character } : { package: of.package ?? '' })}`),
        setHomeVoiceEngine: (of: { character?: string; package?: string }, engine: string) =>
            at<HomeVoicePlan>('PUT', '/api/v1/home/voice', { ...of, engine }),
        noteSetMember: (id: string, kind: 'app' | 'connection', member: string) =>
            at<SetView>('POST', `/api/v1/sets/${encodeURIComponent(id)}/members`, { kind, id: member }),
    };
}

/** Набор вызовов установки (installApi). */
export type InstallApi = ReturnType<typeof installApi>;

/** Язык дома на шлюзе: `null` — не задан (пульт берёт язык системы). */
export interface HouseholdLanguage {
    language: string | null;
    /** A new home's language taken from the computer, settled by nobody yet: the first setup sets it, the same too. */
    guessed?: boolean;
    /** Языки, на которых дом может говорить: ru и en первыми, потом пакеты речи с нашего сервера. */
    speech?: SpeechLanguage[];
}

/** Язык речи: `draft` — пакеты ещё не проверил носитель языка. */
export interface SpeechLanguage {
    code: string;
    status: 'draft' | 'checked';
}

export type EgressMode = 'off' | 'blocked' | 'all' | 'only';
/** «Режим VPN для DuoWave»: все, все кроме отмеченных (их маршрут `direct`), только отмеченные (`server` или подключение). */
export type EgressPick = 'all' | 'except' | 'only';
/** «Если VPN не отвечает» для всех: безопасно (с ключом ждут, Алиса напрямую), все ждут, все напрямую. */
export type EgressOnDownAll = 'safe' | 'wait' | 'direct';
export type EgressSection = 'alice' | 'brain' | 'voice' | 'mcp' | 'apps' | 'own' | 'other';

export interface EgressConnection {
    id: string;
    name: string;
    country: string | null;
    current: string | null;
    up: boolean;
    app: string;
}

export type EgressDecision =
    | { kind: 'direct' }
    | { kind: 'via'; connection: string }
    | { kind: 'down'; connection: string }
    | { kind: 'need'; countries: string[]; wait: boolean };

export type EgressWhy =
    | { kind: 'noConnections' | 'off' | 'all' | 'notChosen' | 'own' | 'noCountry' | 'homeWorks' | 'noData' }
    | { kind: 'catalog'; country: string }
    | { kind: 'learned'; why: string };

export interface EgressRow {
    id: string;
    name: string;
    section: EgressSection;
    hosts: string[];
    keyed: boolean;
    viaEntry: boolean;
    /** `auto`, `direct` или id подключения. */
    route: string;
    onDown: 'wait' | 'direct';
    onDownOwn: boolean;
    decision: EgressDecision;
    why: EgressWhy;
    reach: { blocked?: string[]; only?: string[] } | null;
    learned: { blocked: boolean; why: string; at: string } | null;
    new: boolean;
}

/** A private network by its adapter: the hub is tied to none of them. */
export type PrivateKind = 'tailscale' | 'netbird' | 'zerotier' | 'wireguard' | 'vpn' | 'lan';

/** An address of the hub where other devices may reach it. */
export interface HubReach {
    adapter: string;
    address: string;
    kind: PrivateKind;
    /** The network to add so that its devices count as home; none for the internet itself. */
    network?: string;
    /** Devices in this network count as home already. */
    home: boolean;
    /** An address on the internet. */
    public: boolean;
}

/** «Сети дома»: `.env`'s networks, the added ones, the hub's addresses and how it listens. */
export interface HomeNetworksView {
    base: string[];
    added: string[];
    reaches: HubReach[];
    /** The hub's addresses that face the internet (a public IPv4, a server's public IPv6). */
    exposed: string[];
    /** The one address the hub listens on; null — every address. */
    listens: string | null;
    container: boolean;
    remote: boolean;
}

export interface EgressView {
    mode: EgressMode;
    /** Большой переключатель: `mode` не `off`. */
    on: boolean;
    pick: EgressPick;
    /** «Открывать напрямую то, что работает из страны дома». */
    homeDirect: boolean;
    onDownAll: EgressOnDownAll;
    home: string | null;
    preferred: string | null;
    ownRules: boolean;
    /** id приложения, что даёт подключения («VPN»); null — не поставлено. */
    app: string | null;
    anyReported: boolean;
    connections: EgressConnection[];
    rows: EgressRow[];
    custom: string[];
    reachUpdated: string | null;
}

/** Что сказать пользователю об ошибке запроса: текст шлюза, если он есть. */
export function problemOf(error: unknown): string {
    if (!(error instanceof ApiError)) return tr.common.gatewayUnavailable;
    try {
        const body = JSON.parse(error.body);
        // «Validation Exception» says nothing to a person: the field's own problem does («в папке нет git»).
        if (body?.message === 'Validation Exception' && body.errors && typeof body.errors === 'object') {
            for (const problems of Object.values(body.errors as Record<string, unknown>)) {
                const first = Array.isArray(problems) ? problems.find((problem) => typeof problem === 'string') : typeof problems === 'string' ? problems : undefined;
                if (first) return String(first).slice(0, 200);
            }
        }
        return String(body?.message ?? error.body).slice(0, 200);
    } catch {
        return error.body.slice(0, 200) || tr.common.errorCode(error.status);
    }
}

/** Поле errors ответа-ошибки шлюза: подробности к сообщению (цифры памяти у 428, needs у 409). */
export function errorsOf(error: unknown): Record<string, unknown> | null {
    if (!(error instanceof ApiError)) return null;
    try {
        const errors = JSON.parse(error.body)?.errors;
        return errors && typeof errors === 'object' ? (errors as Record<string, unknown>) : null;
    } catch {
        return null;
    }
}

/** Голосу не хватает модели или файла (409): что именно — для окна «нужна модель». */
export function needsOf(error: unknown): VoiceNeeds | null {
    if (!(error instanceof ApiError) || error.status !== 409) return null;
    const needs = errorsOf(error)?.needs;
    return needs && typeof needs === 'object' && typeof (needs as VoiceNeeds).id === 'string' ? (needs as VoiceNeeds) : null;
}

/** What a press in the common list needs first: a download, or a service's key. */
export function speechNeeds(error: unknown): { title?: string; mb?: number; key?: string } | null {
    if (!(error instanceof ApiError) || error.status !== 409) return null;
    const needs = errorsOf(error)?.needs;
    return needs && typeof needs === 'object' ? needs : null;
}

/** Шлюз предупредил: памяти впритык (428) — можно запустить «всё равно». */
export function isTight(error: unknown): boolean {
    return error instanceof ApiError && error.status === 428;
}

/** «1 возможность, 2 возможности, 5 возможностей». */
export function plural(count: number, one: string, few: string, many: string): string {
    const tens = count % 100;
    const units = count % 10;
    if (tens >= 11 && tens <= 14) return many;
    if (units === 1) return one;
    if (units >= 2 && units <= 4) return few;
    return many;
}

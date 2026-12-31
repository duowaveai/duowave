// Ссылки внутрь пульта: адрес после # называет раздел, вкладку и то, что в ней открыто, — `#/<раздел>/<вкладка>/<id>?…`.
// Например `#/mind/characters/p-0a1b2c3d4e5f?install` (так ведёт «Установить в свой шлюз» на сайте каталога): «Мозг» →
// «Персонажи», карточка персонажа и окно установки. Переходы в пульте пишут адрес, назад и вперёд браузера — читают его;
// до входа адрес ждёт, после входа пульт открывает то, на что он вёл. Нужны сайту, уведомлениям и разделам плагинов.

/** Место в пульте по адресу. */
export interface Place {
    section: string;
    tab?: string;
    /** Что открыто во вкладке: лист подключения, карточка персонажа, пакет. */
    item?: string;
    /** Параметры после «?»: `install` — без значения (пустая строка). */
    query: Record<string, string>;
}

/** Прежние и короткие имена разделов: ссылка с ними ведёт туда же. */
const SECTION_ALIASES: Record<string, string> = {
    voice: 'models',
    brain: 'mind',
};

/** Прежние имена вкладок: «Характер» стал «Персонажами». */
const TAB_ALIASES: Record<string, Record<string, string>> = {
    mind: { character: 'characters', persona: 'characters' },
};

/** A connection of «Мои»: the cube, and its card or window when one is named (`#/cube/mine/connection:<key>`). */
const connection = (item: string | undefined): [string, string | undefined, string | undefined] => ['cube', 'mine', item ? `connection:${item}` : undefined];

/** A device by its id has its page in the settings; the devices all together are on «Дом» (docs/plans/hub-and-devices.md). */
const devicePlace = (item: string | undefined): [string, string | undefined, string | undefined] => (item ? ['settings', 'devices', item] : ['home', 'devices', undefined]);

/**
 * Moved places (docs/plans/simpler-hub.md, stage 2). The dock has «Чат» (`#/chat`, a project's chat `#/chat/<id>`),
 * «Задачи» (`#/tasks`, a task `#/tasks/w-<work>`, a work `#/tasks/<work>`) and «Стол» (`#/desk`, a project's desk
 * `#/desk/<id>`); beside it «Дом» (`#/home`). Settings are `#/settings/<page>/<item>`. The cube is a window, not a
 * place: `#/cube/mine/<id>` and `#/cube/catalog/<id>` open it over the place where the person is (app.tsx). The workshop
 * and the tabs apps put in stay link-only (`#/apps/workshop/<draft>`, `#/apps/ext/<tab>`), with `#/folders` and
 * `#/fitting/<id>`. Every address the panel ever had keeps leading somewhere: the site of the catalog, notices, the
 * search and old bookmarks open the panel by address.
 */
function moved(section: string, tab: string | undefined, item: string | undefined, query: Record<string, string>): [string, string | undefined, string | undefined] {
    switch (section) {
        case 'home':
            // «Дом» lists the devices; a device's page and «Добавить» stand in the settings (hub-and-devices.md).
            return tab === 'devices' ? devicePlace(item) : ['home', undefined, undefined];
        case 'desk':
            return ['desk', tab, undefined];
        case 'widget':
            // One widget by its key; an address with none is the desk.
            return tab ? ['widget', tab, undefined] : ['desk', undefined, undefined];
        case 'apps':
            // «Приложения» before the cube: the desk is a place of its own, the list and the catalog open the cube.
            if (!tab || tab === 'desk') return ['desk', tab === 'desk' ? item : undefined, undefined];
            // «Расписание» was a window of the list until 22.12: it is a page inside «ДиВи».
            if (tab === 'list' && 'schedule' in query) return ['settings', 'time', 'schedule'];
            if (tab === 'list') return ['cube', 'mine', item];
            if (tab === 'catalog') return ['cube', 'catalog', item];
            return ['apps', tab, item];
        case 'projects':
            // Projects are chats now; a task (`w-<work>`) is a page of «Задачи».
            if (tab?.startsWith('w-')) return ['tasks', tab, undefined];
            return ['chat', tab || undefined, undefined];
        case 'works':
            // A work's page is in «Задачи»; its tab (`#/works/<id>/journal`) stays the item.
            return ['tasks', tab || undefined, tab ? item : undefined];
        case 'mind':
            // «Кто отвечает»: the table «Что умеет колонка» stands on the speaker's page.
            if (tab === 'routes') return ['home', 'devices', undefined];
            // «Установить в свой шлюз» on the catalog's site (`#/mind/characters/<id>?install`): the catalog, at this character.
            if (tab === 'characters' && item && 'install' in query) return ['cube', 'catalog', item];
            if (tab === 'brain') return ['settings', 'model', item];
            if (tab === 'voice') return ['settings', 'persona', item];
            if (tab === 'memory') return ['settings', 'memory', item];
            return ['settings', 'character', tab === 'characters' ? item : undefined];
        case 'models':
            // Recognition is hearing: «Голос и слух».
            if (tab === 'recognition') return ['settings', 'voice', 'hearing'];
            return ['settings', 'voice', tab ? item : undefined];
        case 'character':
            if (tab === 'brain') return ['settings', 'model', item];
            if (tab === 'voice') return ['settings', 'persona', item];
            if (tab === 'memory') return ['settings', 'memory', item];
            if (tab === 'characters') return ['settings', 'character', item];
            return ['settings', 'character', undefined];
        case 'house':
            if (tab === 'catalog' || (tab === 'packages' && 'install' in query)) return ['cube', 'catalog', item];
            if (tab === 'packages') return ['cube', 'mine', item];
            if (tab === 'gateway') return ['home', 'devices', undefined];
            if (!tab || tab === 'connectors') return connection(tab ? item : undefined);
            return ['apps', 'ext', tab];
        case 'plugins':
        case 'packages':
            if (tab === 'catalog') return ['cube', 'catalog', item];
            return ['cube', 'mine', tab ? item : undefined];
        case 'skills':
            if (tab === 'catalog') return ['cube', 'catalog', item];
            if (tab === 'memory') return ['settings', 'memory', item];
            if (tab === 'connectors' || tab === 'mcp') return connection(item);
            if (tab === 'workshop') return ['apps', 'workshop', item];
            if (!tab || tab === 'installed' || tab === 'routes' || tab === 'list') return ['cube', 'mine', tab === 'installed' ? item : undefined];
            // A tab an app put into «Приложения» (slot `house.tabs`).
            return ['apps', 'ext', tab];
        case 'magicplace':
            // `#/magicplace/store/<id>`: the catalog, at this package.
            return ['cube', 'catalog', tab === 'store' || !tab ? item : (item ?? tab)];
        case 'workshop': {
            // `#/workshop/drafts/<id>` is a draft; `#/workshop/<id>` too.
            const draft = tab === 'drafts' ? item : (tab ?? item);
            return ['apps', 'workshop', draft];
        }
        case 'journal':
            return ['settings', 'privacy', 'history'];
        case 'egress':
            return ['settings', 'privacy', 'egress'];
        case 'settings':
            switch (tab) {
                case 'station':
                case 'helpers':
                case 'helper':
                case 'placement':
                case 'devices':
                    return devicePlace(item);
                case 'overview':
                    return ['home', undefined, undefined];
                case 'hearing':
                    return ['settings', 'voice', 'hearing'];
                case 'away':
                    return ['settings', 'privacy', 'away'];
                case 'egress':
                    return ['settings', 'privacy', 'egress'];
                case 'history':
                    return ['settings', 'privacy', 'history'];
                case 'dev':
                    return ['settings', 'developer', item];
                case 'brain':
                    return ['settings', 'model', item];
                case 'folders':
                    return ['folders', undefined, undefined];
                // «Подключения» and «Наборы» are groups of «Мои» (docs/plans/simpler-hub.md, stage 3): the cube, at the one named.
                case 'connections':
                    return connection(item);
                case 'agent':
                    if (item?.startsWith('set:')) return ['cube', 'mine', item];
                    return ['settings', tab, item];
                default:
                    return ['settings', tab, item];
            }
        default:
            return [section, tab, item];
    }
}

/** A place, and the row the address asks for (`?row=`), when a former page is a row of another page now. */
type Settled = [string, string | undefined, string | undefined, string?];

/**
 * Rows that went to another page, by the page an address still names (docs/plans/hub-and-devices.md, «Where every row of
 * today goes»). `this`, `hub` and `speaker` are the device's names for an address that does not know its id
 * (`askedDevice` of home-model.ts).
 */
const MOVED_ROWS: Record<string, Record<string, [string, string?]>> = {
    app: { login: ['devices', 'this'], awake: ['devices', 'this'], updates: ['updates'], backYandex: ['devices', 'speaker'] },
    talk: {
        mic: ['devices', 'this'],
        key: ['devices', 'this'],
        aloud: ['devices', 'this'],
        sounds: ['devices', 'this'],
        output: ['devices', 'this'],
        backByVoice: ['devices', 'speaker'],
    },
    privacy: { hub: ['devices', 'hub'] },
};

/**
 * The pages of the settings (docs/plans/hub-and-devices.md), after every former name was led to its page: «Модель» is
 * «Мышление», «Персонаж» and «Время и расписание» are «ДиВи», «Голос и слух» «Разговор», the talk's history «Журнал»;
 * «Приложение» is «Вид и язык», «Обзор» «Дом», «Подключения» «Мои». `row` is the one the address asks for: it is followed to
 * where it stands now.
 */
function settled([section, tab, item]: [string, string | undefined, string | undefined], row: string | undefined): Settled {
    if (section !== 'settings') return [section, tab, item];
    const gone = tab && row ? MOVED_ROWS[tab]?.[row] : undefined;
    if (gone) return ['settings', gone[0], gone[1]];
    switch (tab) {
        case 'model':
            return ['settings', 'thinking', item];
        // «Модели по ролям» is part of «Мышление» since 19.12 (variant Б).
        case 'roles':
            return ['settings', 'thinking', undefined];
        case 'character':
            return ['settings', 'persona', item];
        case 'voice':
        case 'talk':
            return item === 'hearing' ? ['settings', 'talk', undefined, 'hearing'] : ['settings', 'talk', item];
        case 'time':
            return item === 'schedule' ? ['settings', 'persona', 'schedule'] : ['settings', 'persona', undefined, 'quiet'];
        case 'app':
            return ['settings', 'look', undefined];
        case 'language':
            return ['settings', 'look', undefined, 'language'];
        case 'access':
            return [section, tab, item === 'people' ? undefined : item];
        case 'privacy':
            if (item === 'history') return ['settings', 'journal', undefined];
            return item === 'away' ? ['settings', 'privacy', undefined, 'away'] : [section, tab, item];
        case 'overview':
            return ['home', undefined, undefined];
        case 'devices':
            return devicePlace(item);
        case 'connections':
            return connection(item);
        default:
            return [section, tab, item];
    }
}

const withRow = (query: Record<string, string>, row: string | undefined): Record<string, string> => (row ? { ...query, row } : query);

/** Место с прежним именем раздела или вкладки — на его новое место; новое остаётся как есть. */
export function normalizePlace(place: Place): Place {
    const named = SECTION_ALIASES[place.section] ?? place.section;
    const tab = place.tab ? (TAB_ALIASES[named]?.[place.tab] ?? place.tab) : undefined;
    const [section, nextTab, item, row] = settled(moved(named, tab, place.item, place.query), place.query.row);
    return { ...place, section, tab: nextTab, item, query: withRow(place.query, row) };
}

const decode = (part: string): string => {
    try {
        return decodeURIComponent(part);
    } catch {
        return part;
    }
};

/** Часть адреса: всё, кроме «/», «?», «#» и пробелов, остаётся читаемым (двоеточие в id персонажа — тоже). */
const encode = (part: string): string => encodeURIComponent(part).replace(/%3A/gi, ':');

/** Место по адресу (location.hash); пустой адрес — null: пульт открывается как обычно. */
export function parsePlace(hash: string): Place | null {
    const raw = hash.replace(/^#\/?/, '');
    if (!raw) return null;
    const at = raw.indexOf('?');
    const path = at >= 0 ? raw.slice(0, at) : raw;
    const search = at >= 0 ? raw.slice(at + 1) : '';
    const parts = path.split('/').filter(Boolean).map(decode);
    if (parts.length === 0) return null;
    const named = SECTION_ALIASES[parts[0]] ?? parts[0];
    const query: Record<string, string> = {};
    for (const [key, value] of new URLSearchParams(search)) query[key] = value;
    const [section, tab, item, row] = settled(
        moved(named, parts[1] ? (TAB_ALIASES[named]?.[parts[1]] ?? parts[1]) : undefined, parts.length > 2 ? parts.slice(2).join('/') : undefined, query),
        query.row,
    );
    return { section, tab, item, query: withRow(query, row) };
}

/** Адрес места: `#/<раздел>/<вкладка>/<id>?<параметры>`; параметр без значения пишется одним именем. */
export function hashOf(place: Place): string {
    const parts = [place.section];
    if (place.tab) {
        parts.push(place.tab);
        if (place.item) parts.push(place.item);
    }
    const query = Object.entries(place.query)
        .map(([key, value]) => (value ? `${encode(key)}=${encode(value)}` : encode(key)))
        .join('&');
    return `#/${parts.map(encode).join('/')}${query ? `?${query}` : ''}`;
}

const LAST_PLACE = 'panel-last-place';
/** Параметры адреса, которые у места всегда: свой раздел или раздел колонки. Остальные разовые (`?install`). */
const LASTING = ['on'];

/**
 * Где пульт был: раздел, вкладка и открытое в ней, без разовых параметров ссылки. Окно приложения, закрытое и
 * открытое снова, открывается там же (владелец 29.11). Помнится в этом браузере.
 */
export function rememberPlace(place: Place): void {
    const query = Object.fromEntries(Object.entries(place.query).filter(([key]) => LASTING.includes(key)));
    try {
        localStorage.setItem(LAST_PLACE, hashOf({ ...place, query }));
    } catch {
        // приватное окно: место не помнится
    }
}

/** Место, где пульт был в прошлый раз; null — не помнится. */
export function lastPlace(): Place | null {
    try {
        const saved = localStorage.getItem(LAST_PLACE);
        return saved ? parsePlace(saved) : null;
    } catch {
        return null;
    }
}

/** Записать место в адрес: новый шаг истории (назад вернёт прежнее) или замена текущего. */
export function writePlace(place: Place, replace = false): void {
    const next = hashOf(place);
    if (location.hash === next) return;
    try {
        if (replace) history.replaceState(history.state, '', next);
        else history.pushState(history.state, '', next);
    } catch {
        // песочница без истории: хотя бы адрес
        location.hash = next;
    }
}

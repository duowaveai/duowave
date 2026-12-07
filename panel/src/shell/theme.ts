// Выбор темы, режима и вида: что выбрано, применение к странице, память в этом браузере. Сами темы — данные (themes.ts),
// приходят через реестр (definePlugin). Вид — стол и док или боковая панель — выбирается отдельно от темы
// (docs/plans/desk.md). Первую отрисовку до скриптов делает index.html: он читает тот же выбор.
// Тема — человека (владелец, 20.11: поставил в браузере, а в приложении пришлось ставить заново): выбранная тема ещё и
// в памяти пульта на шлюзе (shell/memory.ts, по человеку), и все его окна — браузер, приложение, телефон — берут её.
// У разных людей тема своя. Светлая или тёмная — у устройства: своя у каждого, по умолчанию «Авто», как у системы.

import { useEffect, useState } from 'preact/hooks';

import { TOP_VIA, VIA } from '../via';
import { onPanelMemory, recalled, remember } from './memory';
import { onRegistryChange, registeredPlugins } from './registry';
import { DEFAULT_THEME, Mode, Theme, activeCss, backgroundOf, threeColors } from './themes';

/** Выбор человека: { v: 2, id, mode } — null там, где он не выбирал и действует тема или режим по умолчанию. */
const CHOICE_KEY = 'panel-theme';
/** Прежний ключ пульта — только режим. Пишется для старых сборок. */
const LEGACY_KEY = 'glass-theme';
/** CSS последней применённой темы: index.html вставляет его до загрузки, и выбранная тема не мигает. */
const CSS_KEY = 'panel-theme-css';
/** Ключ темы человека в памяти пульта на шлюзе: id темы. */
const SHARED_KEY = 'theme';
/** The person's background of «Стекло» in the panel's memory on the gateway: { light?, dark? }, ids of backgrounds. */
const SHARED_BG_KEY = 'theme-bg';
/**
 * The person's theme in short, for whoever builds them a widget (docs/plans/widgets-apps.md, §2; the Workshop reads it):
 * `{ id, style, light: { bg, text, accent }, dark: {…} }`. Written whenever the theme changes and when the panel starts.
 */
const SHARED_LOOK_KEY = 'theme-look';

/** Режим, который выбирает человек: светлый, тёмный или «Авто» — как у системы, и меняется вместе с ней. */
export type ModePick = Mode | 'auto';

const isPick = (value: unknown): value is ModePick => value === 'light' || value === 'dark' || value === 'auto';

/**
 * Темы, которых больше нет (10.11.2026): «Простор» и «Минимал · панель». Их выбор — тема по умолчанию. Вида
 * «Боковая панель» тоже больше нет (docs/plans/one-interface.md, stage 2): каркас один. «Стекло» вернулось 06.12.2026
 * новой темой по умолчанию (docs/plans/glass-theme.md): кто выбирал прежнее, получает новое.
 */
const RETIRED = new Set(['prostor', 'minimal-panel']);

/** Background picked for each mode, an id of the theme's `backgrounds`; missing — the theme's default. */
export type BackgroundPick = Partial<Record<Mode, string>>;

interface Choice {
    /** Тема, которую выбрал человек; null — тема по умолчанию. */
    id: string | null;
    /** Режим, который выбрал человек; null — режим темы, а у темы без своего — как у системы («Авто»). */
    mode: ModePick | null;
    /** Background of each mode, for a theme that has backgrounds («Стекло»). */
    bg: BackgroundPick;
}

const BG_ID = /^[a-z0-9-]{1,40}$/;

/** A background pick from stored data: only known modes and plain ids. */
function bgOf(value: unknown): BackgroundPick {
    const pick: BackgroundPick = {};
    if (!value || typeof value !== 'object') return pick;
    for (const mode of ['light', 'dark'] as const) {
        const id = (value as Record<string, unknown>)[mode];
        if (typeof id === 'string' && BG_ID.test(id)) pick[mode] = id;
    }
    return pick;
}

const sameBg = (a: BackgroundPick, b: BackgroundPick): boolean => a.light === b.light && a.dark === b.dark;

function read(key: string): string | null {
    try {
        return localStorage.getItem(key);
    } catch {
        return null;
    }
}

function store(key: string, value: string): void {
    try {
        localStorage.setItem(key, value);
    } catch {
        // приватное окно: выбор живёт до перезагрузки
    }
}

/**
 * Выбор, с которым страница уже отрисована: index.html прочёл его до загрузки пульта (data-theme-pick и
 * data-mode-pick на <html>). Выбор удалённой темы — тема по умолчанию.
 */
function initialChoice(): Choice {
    const root = document.documentElement;
    const mode = root.dataset.modePick;
    const id = root.dataset.themePick || null;
    return { id: id && !RETIRED.has(id) ? id : null, mode: isPick(mode) ? mode : null, bg: storedChoice()?.bg ?? {} };
}

/** Выбор, как он записан сейчас: { v: 2, id, mode }. Запись постарше — не выбор (её читает только index.html). */
function storedChoice(): Choice | null {
    try {
        const raw = JSON.parse(read(CHOICE_KEY) ?? 'null') as { v?: unknown; id?: unknown; mode?: unknown; bg?: unknown } | null;
        if (!raw || raw.v !== 2) return null;
        const id = typeof raw.id === 'string' && !RETIRED.has(raw.id) ? raw.id : null;
        return { id, mode: isPick(raw.mode) ? raw.mode : null, bg: bgOf(raw.bg) };
    } catch {
        return null;
    }
}

let choice: Choice = initialChoice();
const listeners = new Set<() => void>();

function systemMode(): Mode {
    try {
        return matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
    } catch {
        return 'dark';
    }
}

/** Что выбрано в переключателе: выбор человека, иначе режим темы, иначе «Авто». */
function pickOf(theme: Theme): ModePick {
    return choice.mode ?? theme.defaultMode ?? 'auto';
}

/** Режим на странице: выбранный, у «Авто» — как у системы сейчас. */
function modeOf(theme: Theme): Mode {
    const pick = pickOf(theme);
    return pick === 'auto' ? systemMode() : pick;
}

/** Темы всех включённых плагинов; встроенная — первой. Тема с тем же id из плагина позже заменяет прежнюю. */
export function availableThemes(): Theme[] {
    const byId = new Map<string, Theme>();
    for (const plugin of registeredPlugins()) for (const theme of plugin.themes ?? []) byId.set(theme.id, theme);
    if (!byId.has(DEFAULT_THEME.id)) byId.set(DEFAULT_THEME.id, DEFAULT_THEME);
    return [...byId.values()];
}

/** Тема, которая сейчас на странице: выбранная, а если её нет (плагин выключен или ещё не загружен) — по умолчанию. */
export function currentTheme(): Theme {
    const id = choice.id ?? DEFAULT_THEME.id;
    return availableThemes().find((theme) => theme.id === id) ?? DEFAULT_THEME;
}


/**
 * Применить выбор к странице: режим, тема и вид — в атрибуты <html>, токены темы — правилом в <style id="theme">, цвет
 * панели браузера — в meta theme-color. Помнит выбор человека, даже если его темы сейчас нет: плагин может прийти
 * позже, и тогда тема встанет сама.
 */
export function applyTheme(): void {
    const theme = currentTheme();
    const mode = modeOf(theme);
    const root = document.documentElement;
    root.dataset.theme = mode;
    root.dataset.themeId = theme.id;
    // Материал — «Минимал»; стекло — второй слой поверх него (ui/glass-material.css).
    root.dataset.look = 'minimal';
    if (theme.material === 'glass') root.dataset.material = 'glass';
    else delete root.dataset.material;
    // Рисованный фон темы (backdrop.tsx): стол над ним прозрачный (ui/desk.css).
    if (theme.backdrop?.[mode]) root.dataset.backdrop = 'on';
    else delete root.dataset.backdrop;
    let style = document.getElementById('theme') as HTMLStyleElement | null;
    if (!style) {
        style = document.createElement('style');
        style.id = 'theme';
        document.head.appendChild(style);
    }
    const background = choice.bg[mode] ?? null;
    const css = activeCss(theme, mode, background);
    if (style.textContent !== css) style.textContent = css;
    const bg = (theme.backgrounds ? backgroundOf(theme, mode, background)?.[mode].bg : null) ?? theme.palette[mode].bg;
    if (bg) document.querySelector('meta[name="theme-color"]')?.setAttribute('content', bg);
    // Окно колонки рамкой в пульте компьютера (via.ts) — та же страница и то же хранилище, но темы пакетов у колонки
    // свои: оно красится выбором компьютера и ничего в его память не пишет, иначе пульт компьютера мигнёт чужой темой.
    // Пульт колонки во всё окно (TOP_VIA, docs/plans/panel-rebuild.md, этап 4) — тот пульт, которым человек и
    // пользуется: его выбор помнится, и страница компьютера в нём (`?own=`) красится так же.
    if (VIA && !TOP_VIA) return;
    store(CHOICE_KEY, JSON.stringify({ v: 2, id: choice.id, mode: choice.mode, bg: choice.bg }));
    // Старые сборки «auto» не знают: им — режим, что на экране.
    store(LEGACY_KEY, mode);
    store(CSS_KEY, JSON.stringify({ id: theme.id, mode, css, look: 'minimal', material: theme.material ?? '' }));
    shareLook(theme);
}

/**
 * The look of the theme on the page into the person's memory: both modes, since the mode belongs to each device. Not
 * a theme being tried, and not the default standing in for a chosen theme whose package has not come yet.
 */
function shareLook(theme: Theme): void {
    if (!SHARES || isTrial(choice.id) || isTrial(theme.id)) return;
    if (choice.id && theme.id !== choice.id) return;
    const style = theme.material === 'glass' ? 'glass' : theme.id === 'minimal' ? 'minimal' : 'flat';
    // Keys in the order the gateway keeps them: the same look read back is not written again.
    remember(SHARED_LOOK_KEY, { dark: threeColors(theme, 'dark', choice.bg.dark), id: theme.id, light: threeColors(theme, 'light', choice.bg.light), style });
}

function changed(): void {
    applyTheme();
    for (const listener of [...listeners]) listener();
}

function choose(next: Choice): void {
    choice = next;
    changed();
}

/** Временная тема: примерка (`fitting-`) или мастерская (`preview-`) — только в этом окне, в память человека не идёт. */
const isTrial = (id: string | null): boolean => !!id && (id.startsWith('fitting-') || id.startsWith('preview-'));

/**
 * Окно колонки рамкой в пульте компьютера (via.ts) красится выбором компьютера и ничего не помнит (см. applyTheme) —
 * за темой человека оно не ходит и её не пишет.
 */
const SHARES = !(VIA && !TOP_VIA);

/**
 * Другая тема. Режим остаётся, какой у этого устройства: выбранный здесь или «Авто». Настоящая тема (не примерка) —
 * ещё и в память человека: другие его окна возьмут её.
 */
export const setTheme = (id: string): void => {
    choose({ ...choice, id });
    if (SHARES && !isTrial(id)) remember(SHARED_KEY, id);
};
export const setMode = (mode: ModePick): void => choose({ ...choice, mode });
/** The background of one mode; the other mode keeps its own. Also into the person's memory, like the theme. */
export const setBackground = (mode: Mode, id: string): void => {
    const bg = { ...choice.bg, [mode]: id };
    choose({ ...choice, bg });
    if (SHARES) remember(SHARED_BG_KEY, bg);
};

// Выбор поменяли в другой странице этого пульта — в другой вкладке, в пульте колонки вокруг страницы компьютера
// (`?own=`) или в ней самой: эта страница красится так же. Запись того же выбора события не даёт — круга нет.
try {
    window.addEventListener('storage', (event) => {
        if (event.key === CHOICE_KEY) {
            const next = storedChoice();
            if (!next || (next.id === choice.id && next.mode === choice.mode && sameBg(next.bg, choice.bg))) return;
            choice = next;
        } else {
            return;
        }
        changed();
    });
} catch {
    // без окна (тесты) следить не за чем
}

// Тему поменяли в другом окне этого человека (или память пришла со шлюза при входе и при возвращении на вкладку):
// эта страница берёт её, а режим оставляет свой. Пока здесь примеряют тему — примерка не сбивается: тема человека
// встанет, когда примерку закроют (она возвращает тему, что была до неё).
function followPerson(): void {
    if (!SHARES || isTrial(choice.id)) return;
    const shared = recalled<unknown>(SHARED_KEY);
    const id = typeof shared === 'string' && shared && !RETIRED.has(shared) && !isTrial(shared) ? shared : choice.id;
    const kept = recalled<unknown>(SHARED_BG_KEY);
    const bg = kept === undefined ? choice.bg : bgOf(kept);
    if (id === choice.id && sameBg(bg, choice.bg)) return;
    choice = { ...choice, id, bg };
    changed();
}
followPerson();
onPanelMemory(followPerson);

// «Авто»: система перешла из светлого в тёмный (вечер, ночной режим) — страница следом, без перезагрузки.
// Событие смены приходит не везде (окно в фоне, встроенный WebKit) — поэтому ещё сверка, когда в окно вернулись.
function followSystem(): void {
    if (pickOf(currentTheme()) === 'auto' && document.documentElement.dataset.theme !== systemMode()) changed();
}
try {
    matchMedia('(prefers-color-scheme: light)').addEventListener('change', followSystem);
    window.addEventListener('focus', followSystem);
    document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && followSystem());
} catch {
    // без окна или matchMedia (тесты, старый движок) — режим берётся при загрузке
}

// Плагин принёс или убрал тему: выбранная могла появиться или пропасть.
onRegistryChange(() => {
    applyTheme();
    for (const listener of [...listeners]) listener();
});

/** Тема, режим и вид для компонентов: перерисовка, когда их меняют здесь или в другом месте пульта. */
export function useTheme(): {
    theme: Theme;
    mode: Mode;
    /** Что выбрано: светлый, тёмный или «Авто». */
    pick: ModePick;
    themes: Theme[];
    setTheme: (id: string) => void;
    setMode: (mode: ModePick) => void;
    toggleMode: () => void;
    /** The background of the mode shown now: its id, or null for a theme without backgrounds. */
    background: string | null;
    setBackground: (mode: Mode, id: string) => void;
} {
    const [, rerender] = useState(0);
    useEffect(() => {
        const update = () => rerender((n) => n + 1);
        listeners.add(update);
        return () => {
            listeners.delete(update);
        };
    }, []);
    const theme = currentTheme();
    const mode = modeOf(theme);
    return {
        theme,
        mode,
        pick: pickOf(theme),
        themes: availableThemes(),
        setTheme,
        setMode,
        toggleMode: () => setMode(mode === 'dark' ? 'light' : 'dark'),
        background: theme.backgrounds ? (backgroundOf(theme, mode, choice.bg[mode])?.id ?? null) : null,
        setBackground,
    };
}

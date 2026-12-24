// Части пульта у приложений на ходу (docs/plans/plugins.md, этап 5; docs/plans/bus.md, «Один способ»): темы пакетов и
// части включённых приложений приходят с шлюза, а не из сборки пульта. Тема — данные, она встаёт в «Вид пульта» сразу.
// Карточки приложения (`contributes.panel.cards`) — данные, их рисует пульт (cards/). Свой `panel.js` у приложения
// работает только в его окошке — изолированном фрейме (frame/host.tsx): пульт узнаёт, что он приносит, и рисует его
// разделы и виджеты окошками. Всё регистрируется тем же registerPlugin, что встроенное в пульт (builtin.tsx), под id
// `package.<id>`: разделы и вклады живут в своих границах ошибок и в его области (PluginScope): `usePanelState().version`
// у них — номер перемены его пакета (plugins/versions.ts). Выключили приложение — его вклады уходят из пульта.
// `?safe=1` в адресе пульта — безопасный режим: ни тем пакетов, ни частей приложений.

import { FunctionComponent, h } from 'preact';

import { CardSpec, PanelPart, api } from '../api';
import { AppCard } from '../cards/card';
import { tr, language } from '../i18n';
import { framedPlugin, probeShape, probeState } from '../frame/host';
import { IconPackage } from '../icons';
import { AppWindow } from '../mcp-view/app-window';
import { windowContributions } from '../mcp-view/app-window-model';
import { icons } from '../sdk';
import { type AppMark, setMarks } from '../shell/app-marks';
import type { SectionDef } from '../shell/sections';
import type { SlotContribution } from '../shell/slot';
import { AppInfo, PanelPlugin, registerPlugin, unregisterPlugin } from '../shell/registry';
import { whoIsIn } from '../shell/memory';
import { normalizeTheme } from '../shell/themes';
import { gw } from '../via';
import { PluginScope } from './versions';

/** Безопасный режим пульта: ?safe=1. */
export function panelSafeMode(): boolean {
    try {
        return new URLSearchParams(location.search).get('safe') === '1';
    } catch {
        return false;
    }
}

/** Значения настроек плагинов пульта — для useSettings. */
export const packageSettings = new Map<string, Record<string, unknown>>();

/**
 * Кто ждёт новых значений настроек (useSettings): пульт дочитывает части пакетов уже после своей перемены, и без
 * этого окно приложения видело бы сохранённую из него же настройку только со следующей переменой пульта.
 */
const settingsListeners = new Set<() => void>();

export function onPackageSettings(listener: () => void): () => void {
    settingsListeners.add(listener);
    return () => {
        settingsListeners.delete(listener);
    };
}

/** Что загружено у каждого пакета: модуль, стили, окошко ли, карточки — одной строкой, чтобы сравнить. */
const loaded = new Map<string, string>();
const THEMES_ID = 'packages.themes';
const pluginKey = (id: string): string => `package.${id}`;

/** The list of the apps' parts was read once; the last read failed (the hub is away). */
let listRead = false;
let listFailed = false;
/** For whom the list was read: the hub leaves out the apps a person is outside of. */
let listFor: string | null = null;
/** The parts as the last read said, by the plugin they come as: `package.<id>`. */
const listed = new Set<string>();
const partsListeners = new Set<() => void>();

/** Why a widget is not here: its app's parts are still read, the hub does not answer, the app is off or taken away, or nothing of it is missing. */
export type PartState = 'reading' | 'away' | 'off' | 'here';

/** The state of the app a widget key names (`package.<id>.<widget>`); a built-in widget's app is always here. */
export function partStateOf(key: string): PartState {
    if (!key.startsWith('package.')) return 'here';
    if ([...listed].some((plugin) => key.startsWith(`${plugin}.`))) return 'here';
    if (listFailed) return 'away';
    return listRead ? 'off' : 'reading';
}

/**
 * How the apps' parts stand for whoever is signed in: read once, so what is not in the registry is not here; still
 * coming; the hub did not answer and is asked again.
 */
export function partsNow(): 'here' | 'coming' | 'away' {
    if (panelSafeMode() || (listRead && listFor === whoIsIn())) return 'here';
    return listFailed ? 'away' : 'coming';
}

/** Told when the list of the apps' parts was read, or was not. */
export function onParts(listener: () => void): () => void {
    partsListeners.add(listener);
    return () => partsListeners.delete(listener);
}

function partsTold(): void {
    for (const listener of [...partsListeners]) listener();
}

/** Включён ли плагин на этом шлюзе: его часть пульта загружена (у помощника — компьютера). */
export function enabledHere(id: string): boolean {
    return loaded.has(id);
}

/** Компонент плагина в его области: SDK знает, чей он (usePanelState). */
function inScope<P>(id: string, Component: FunctionComponent<P>): FunctionComponent<P> {
    const Scoped: FunctionComponent<P> = (props) => h(PluginScope.Provider, { value: id }, h(Component as FunctionComponent<object>, props as object));
    Scoped.displayName = `${id}:${Component.displayName || Component.name || 'вклад'}`;
    return Scoped;
}

/** Разделы и вклады плагина — каждый в его области. */
function scoped(id: string, plugin: PanelPlugin): PanelPlugin {
    return {
        ...plugin,
        sections: plugin.sections?.map((section) => ({
            ...section,
            Screen: inScope(id, section.Screen),
            Badge: section.Badge && inScope(id, section.Badge),
        })),
        slots:
            plugin.slots &&
            Object.fromEntries(
                Object.entries(plugin.slots).map(([name, list]) => [
                    name,
                    Array.isArray(list) ? list.map((entry) => (entry?.Component ? { ...entry, Component: inScope(id, entry.Component) } : entry)) : list,
                ]),
            ),
    };
}

/** Перечитать темы пакетов сейчас: поставленная тема на пульте сразу, не дожидаясь перемены пакетов (shell/theme-apply.ts). */
export async function syncThemes(): Promise<void> {
    try {
        const { themes } = await api.packageThemes();
        const list = themes.map((entry) => normalizeTheme(entry.theme)).filter((theme) => theme !== null);
        if (list.length > 0) registerPlugin({ id: THEMES_ID, themes: list });
        else unregisterPlugin(THEMES_ID);
    } catch {
        // шлюз постарше или нет права — темы пакетов просто не показываем
    }
}

/** Карточки приложения — виджеты стола: данные от его функции, рисует пульт. */
function cardWidgets(part: PanelPart): SlotContribution[] {
    return (part.cards ?? [])
        .filter((spec: CardSpec) => spec && typeof spec.id === 'string' && typeof spec.function === 'string')
        .map((spec: CardSpec) => ({
            id: `card.${spec.id}`,
            title: spec.title ?? part.title,
            icon: (spec.icon && (icons as Record<string, SlotContribution['icon']>)[spec.icon]) || undefined,
            // A card's old `large` is wide on the grid; it takes all four sizes (docs/plans/desk-widgets.md, «Grid and sizes»).
            size: spec.size === 'large' ? 'wide' : spec.size === 'wide' || spec.size === 'tall' ? spec.size : 'small',
            initial: spec.initial ?? false,
            // Чья карточка — подписью справа; совпадает с её заголовком — просто «приложение», как у прежних виджетов.
            // Не вписан ключ — «ждёт ключ» (docs/plans/audio-interface.md, «На стол голосом»).
            // Сервис отказал ключу — «ключ отказал» (docs/plans/app-key-rights.md).
            source: part.waits?.length
                ? tr.core.waitsKey
                : part.refused?.length
                  ? tr.core.keyRefused
                  : (spec.title ?? part.title) === part.title
                  ? tr.core.sourceApp
                  : part.title,
            // The frame says it by the name (docs/plans/desk-widgets.md): the card cannot read its service without it.
            alert: part.waits?.length ? tr.core.waitsKey : part.refused?.length ? tr.core.keyRefused : undefined,
            Component: (() => h(AppCard, { app: part.id, spec })) as SlotContribution['Component'],
        }));
}

/** Its pages take the whole place between the top bar and the dock (`menu.fill`). */
const fills = (part: PanelPart): boolean => !!part.menu && part.menu.fill === true;

/** An app's HTML window (`window.html`): a screen of its own, opened by a link, and a desk tile. */
function windowParts(part: PanelPart): { sections: SectionDef[]; widgets: SlotContribution[] } {
    const own = part.window;
    const { section, tile } = windowContributions(part);
    if (!own) return { sections: [], widgets: [] };
    const icon = (own.icon && (icons as Record<string, SlotContribution['icon']>)[own.icon]) || undefined;
    const props = { app: part.id, page: own.page, title: part.title, prefersBorder: own.prefersBorder, languages: part.languages };
    const fill = fills(part);
    const Screen: FunctionComponent = () => h(AppWindow, { ...props, mode: 'screen', fill });
    return {
        sections: section
            ? [{ id: section.id, title: section.title, icon: (icon ?? IconPackage) as SectionDef['icon'], iconName: own.icon, order: 500, nav: section.nav, fill, Screen }]
            : [],
        widgets: tile
            ? [
                  {
                      id: tile.id,
                      title: tile.title,
                      icon,
                      size: tile.size,
                      sizes: tile.sizes,
                      tall: true,
                      initial: tile.initial,
                      source: tr.core.sourceApp,
                      Component: (() => h(AppWindow, { ...props, mode: 'tile' })) as SlotContribution['Component'],
                  },
              ]
            : [],
    };
}

/** Модуль пульта приложения — всегда в его окошке: пульт узнаёт разведкой, что он приносит, и рисует окошками. */
async function moduleOf(part: PanelPart): Promise<PanelPlugin> {
    if (!part.module) return { id: pluginKey(part.id) };
    const module = gw(part.module);
    const styles = part.styles ? gw(part.styles) : null;
    const shape = await probeShape(part.id, module, styles, probeState(part.id, part.settings ?? {}));
    return framedPlugin(pluginKey(part.id), part.id, module, styles, shape, fills(part));
}

/**
 * Pauses before a part whose module did not load is tried again. Through the pass a station's `panel.js` fails while the
 * station restarts or is away (the parts' list comes from the copy, the file does not), or when it answers slower than
 * the probe waits: kept as loaded, such a part stayed away until the window was opened again (07.12: «Неоновая змейка»
 * missing on a Turbo's desk while the station had it on). After the last pause it waits for the next change of packages.
 */
const RETRY_MS = [15_000, 30_000, 60_000, 120_000, 300_000];
let retries = 0;
let retryTimer: ReturnType<typeof setTimeout> | undefined;

function retryLater(): void {
    if (retryTimer !== undefined || retries >= RETRY_MS.length) return;
    retryTimer = setTimeout(() => {
        retryTimer = undefined;
        retries++;
        void syncParts();
    }, RETRY_MS[retries]);
}

/** What the menu knows of an app (shell/app-places.ts); an older hub does not say where it came from. */
function infoOf(part: PanelPart): AppInfo {
    const from = part.origin ? { builtIn: part.origin === 'bundled' || part.origin === 'system' } : {};
    return { id: part.id, title: part.title, menu: part.menu, ...(part.others ? { others: true } : {}), ...from };
}

/** The reads of the list in the order they were asked: an answer that comes after a newer one is late. */
let asked = 0;
let answered = 0;

/** The hub's list of the apps' parts, and what the rows of the menu show of them. */
async function readParts(): Promise<PanelPart[]> {
    const who = whoIsIn();
    const turn = ++asked;
    const { parts } = await api.packagePanelParts();
    if (turn > answered) {
        answered = turn;
        setMarks(who, new Map(parts.map((part): [string, AppMark] => [part.id, { picture: part.picture, badge: part.badge }])));
    }
    return parts;
}

/** Several apps that count at once are one read. */
const MARKS_MS = 300;
let marksReading = false;
let marksAgain = false;

/**
 * An app counted anew (`packages.data` with the change `badge`): the marks are read again, one read at a time and the
 * last change never lost. The apps themselves stay as they are.
 */
export async function syncMarks(): Promise<void> {
    marksAgain = true;
    if (marksReading || panelSafeMode()) return;
    marksReading = true;
    while (marksAgain) {
        await new Promise((done) => setTimeout(done, MARKS_MS));
        marksAgain = false;
        // The hub is away: the list is read whole when it is back.
        await readParts().catch(() => undefined);
    }
    marksReading = false;
}

async function syncParts(): Promise<void> {
    const who = whoIsIn();
    let parts;
    try {
        parts = await readParts();
    } catch {
        // The hub away with no copy of the list yet: asked again after a pause.
        listFailed = true;
        partsTold();
        retryLater();
        return;
    }
    const seen = new Set<string>();
    let settingsChanged = false;
    let failed = false;
    for (const part of parts) {
        seen.add(part.id);
        const values = part.settings ?? {};
        if (JSON.stringify(packageSettings.get(part.id) ?? null) !== JSON.stringify(values)) settingsChanged = true;
        packageSettings.set(part.id, values);
        // Язык пульта — в подписи: сменили язык — разведка окошка заново, подписи разделов и виджетов на новом языке.
        const signature = JSON.stringify([language(), part.title, part.module ?? null, part.styles ?? null, part.cards ?? [], part.window ?? null, part.languages ?? [], part.origin ?? null, part.menu ?? null, part.others ?? false]);
        if (loaded.get(part.id) === signature) continue;
        loaded.set(part.id, signature);
        let plugin: PanelPlugin = { id: pluginKey(part.id) };
        try {
            plugin = await moduleOf(part);
        } catch (error) {
            console.error(`Пульт: плагин «${part.title}» (${part.id} ${part.version}) не загрузился`, error);
            // Not loaded: the next sync tries it again (its cards still stand meanwhile).
            loaded.delete(part.id);
            failed = true;
        }
        const cards = cardWidgets(part);
        const windows = windowParts(part);
        cards.push(...windows.widgets);
        if (cards.length > 0) plugin = { ...plugin, slots: { ...plugin.slots, 'desk.widgets': [...(plugin.slots?.['desk.widgets'] ?? []), ...cards] } };
        if (windows.sections.length > 0) plugin = { ...plugin, sections: [...(plugin.sections ?? []), ...windows.sections] };
        const brings = (plugin.sections?.length ?? 0) > 0 || Object.values(plugin.slots ?? {}).some((list) => list.length > 0) || (plugin.themes?.length ?? 0) > 0;
        if (brings) registerPlugin(scoped(part.id, { ...plugin, app: infoOf(part) }));
        else unregisterPlugin(pluginKey(part.id));
    }
    for (const id of [...loaded.keys()]) {
        if (seen.has(id)) continue;
        loaded.delete(id);
        packageSettings.delete(id);
        unregisterPlugin(pluginKey(id));
    }
    // Said when the parts stand in the registry: a widget is «off» only after its app had its turn.
    listed.clear();
    for (const id of seen) listed.add(pluginKey(id));
    listRead = true;
    listFor = who;
    listFailed = false;
    partsTold();
    if (settingsChanged) for (const listener of settingsListeners) listener();
    if (failed) retryLater();
    else retries = 0;
}

/** Привести пульт в согласие с пакетами шлюза: темы и модули плагинов. */
export async function syncPackages(): Promise<void> {
    if (panelSafeMode()) return;
    // A change of packages (or a new sign-in) starts the pauses for failed parts over.
    retries = 0;
    await Promise.all([syncThemes(), syncParts()]);
}

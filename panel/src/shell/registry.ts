// Реестр пульта: что принесли плагины — разделы, вклады в слоты, темы. Встроенное (builtin.tsx) приходит сюда тем же
// путём, что потом придут плагины с шлюза (этап 5: import('/plugins/<id>/panel.js') → registerPlugin(модуль.default)).
// Ядро пульта не знает, какие разделы и карточки есть: оболочки и экраны читают их отсюда.

import { useEffect, useState } from 'preact/hooks';

import type { PartMenu } from '../api';
import { addressesOf } from './addresses';
import type { SectionDef } from './sections';
import type { SlotContribution } from './slot';
import type { Theme } from './themes';

/** What the menu needs to know of an app that came as a package (docs/plans/app-places.md). */
export interface AppInfo {
    /** The package's id. */
    id: string;
    title: string;
    /** Built into the hub: nobody chose it, so it waits in the setup. None: an older hub that does not say. */
    builtIn?: boolean;
    /** A personal app that somebody else of the home installed: it waits there for this person too. */
    others?: boolean;
    /** What it says of its place in the menu; `false`, it is never offered there. */
    menu?: false | PartMenu;
}

/** Что плагин приносит в пульт. Тот же вид у встроенного: builtin.tsx. */
export interface PanelPlugin {
    id: string;
    sections?: SectionDef[];
    /** Вклады по именам слотов: 'home.cards', 'header.actions', 'house.tabs', 'say.extras'. */
    slots?: Record<string, SlotContribution[]>;
    themes?: Theme[];
    /** The package behind it; none for what is built into the panel. */
    app?: AppInfo;
}

/**
 * Описание плагина пульта. Модуль плагина отдаёт его по умолчанию (`export default definePlugin({…})`), а
 * регистрирует пульт — registerPlugin: так он сам решает, что включено (безопасный режим, выключенные плагины).
 */
export function definePlugin(plugin: PanelPlugin): PanelPlugin {
    if (!plugin.id || !/^[a-z0-9][a-z0-9._-]*$/.test(plugin.id)) throw new Error(`Плагин пульта: id «${plugin.id}» — латиница, цифры, «.», «_», «-»`);
    return plugin;
}

const plugins = new Map<string, PanelPlugin>();
const listeners = new Set<() => void>();
let revision = 0;

const changed = (): void => {
    revision += 1;
    for (const listener of [...listeners]) listener();
};

/**
 * Включить плагин в пульте; тот же id ещё раз — новая версия на месте старой. An app's page gets a free address here
 * (addresses.ts): it cannot take the chat's, nor another app's.
 */
export function registerPlugin(plugin: PanelPlugin): void {
    plugins.set(plugin.id, addressed(plugin));
    changed();
}

function addressed(plugin: PanelPlugin): PanelPlugin {
    const pages = plugin.sections ?? [];
    if (!plugin.app || pages.length === 0) return plugin;
    const others = [...plugins.values()].filter((other) => other.id !== plugin.id);
    const taken = (name: string): boolean => others.some((other) => other.sections?.some((page) => page.id === name));
    const addresses = addressesOf(plugin.app.id, pages.map((page) => page.id), taken);
    return { ...plugin, sections: pages.map((page, at) => ({ ...page, id: addresses[at], own: page.id })) };
}

export function unregisterPlugin(id: string): void {
    if (plugins.delete(id)) changed();
}

export function registeredPlugins(): PanelPlugin[] {
    return [...plugins.values()];
}

/** Подписка на перемены реестра; возвращает отписку. */
export function onRegistryChange(listener: () => void): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

/** Перерисовать компонент, когда реестр меняется (плагин включили, выключили, обновили). */
export function useRegistry(): number {
    const [seen, setSeen] = useState(revision);
    useEffect(() => {
        const sync = () => setSeen(revision);
        sync();
        return onRegistryChange(sync);
    }, []);
    return seen;
}

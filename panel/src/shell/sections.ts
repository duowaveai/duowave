// Реестр разделов: «Колонка», «Мозг», «Голос», «Дом», «Журнал» — встроенные записи (builtin.tsx), рядом встанут
// разделы плагинов. Оболочка строит навигацию отсюда и не знает, какие разделы есть. Образец — stations/index.ts.

import type { FunctionComponent } from 'preact';

import { can } from '../api';
import { type AppInfo, type PanelPlugin, registeredPlugins, useRegistry } from './registry';

export type Icon = FunctionComponent<{ size?: number }>;

/** Раздел пульта: оболочка строит из разделов навигацию, экран раздела рисует его содержимое. */
export interface SectionDef {
    id: string;
    title: string;
    icon: Icon;
    /** Экран раздела. Данные берёт из контекста пульта (usePanel) — пропсов у него нет. */
    Screen: FunctionComponent;
    /** Право из /auth/me, без которого раздела не видно. Нет — раздел виден всем вошедшим. */
    permission?: string;
    /** Порядок в навигации: меньше — раньше. Встроенные — 10, 20, 30…; плагину лучше брать промежутки. */
    order: number;
    /**
     * Где раздел в навигации: 'main' — на панели вкладок и в боковой панели; 'more' — только в боковой панели и по
     * ссылкам (журнал: на панели вкладок для него нет места); 'link' — только по ссылке, без ячейки в доке и в боковой
     * панели («Примерка» черновика: её открывает плитка, полоса или колонка). По умолчанию 'main'.
     */
    nav?: 'main' | 'more' | 'link';
    /** Метка у раздела в навигации (точка новой версии у «Дома»). Компонент — может держать свои хуки. */
    Badge?: FunctionComponent;
    /** The name of its icon among the panel's own (sdk): what the browser keeps for the first drawing (menu-apps.ts). */
    iconName?: string;
    /** An app's page: the name the app gave it. Its address (`id`) is another one when that name was taken (addresses.ts). */
    own?: string;
    /** The page takes the whole place between the top bar and the dock, without the box, and scrolls itself. */
    fill?: boolean;
    /**
     * Which shell has the section (docs/plans/one-interface.md): 'one' — only the one interface of the home's panel,
     * 'legacy' — only the former shell (a Turbo's own panel, a speaker's panel through this computer). Without it — both.
     */
    mode?: 'one' | 'legacy';
}

/** Разделы, которые видит этот вход, по порядку. Раздел с тем же id из плагина позже заменяет прежний. */
export function visibleSections(): SectionDef[] {
    const byId = new Map<string, SectionDef>();
    for (const plugin of registeredPlugins()) for (const section of plugin.sections ?? []) byId.set(section.id, section);
    return [...byId.values()]
        .filter((section) => section.mode !== 'legacy' && (!section.permission || can(section.permission)))
        .sort((a, b) => a.order - b.order);
}

/** То же для компонентов: перерисовка, когда плагин принёс или убрал раздел. */
export function useSections(): SectionDef[] {
    useRegistry();
    return visibleSections();
}

/** An app's part of the panel by the package's id; a built-in one by its own. */
export function pluginOf(app: string): PanelPlugin | undefined {
    return registeredPlugins().find((plugin) => plugin.id === app || plugin.id === `package.${app}`);
}

/** An app's name for a person; its package's id only while its part of the panel is not here (a draft of the workshop). */
export function appTitle(app: string): string {
    return pluginOf(app)?.app?.title ?? app;
}

const allowed = (section: SectionDef): boolean => section.mode !== 'legacy' && (!section.permission || can(section.permission));

/**
 * The page an app opens with: its first one that is not `nav: 'link'`, else its first. The one rule for the app's card, a
 * shortcut, the hub's line in the chat and the menu.
 */
export function appPageOf(app: string): SectionDef | null {
    const pages = (pluginOf(app)?.sections ?? []).filter(allowed);
    return pages.find((page) => page.nav !== 'link') ?? pages[0] ?? null;
}

/** An app that may stand in the menu (docs/plans/app-places.md): a package with a page this person may open. */
export interface MenuApp extends AppInfo {
    page: SectionDef;
    /** The addresses of all its pages. */
    pages: string[];
}

/** The apps here now that may stand in the menu, whatever the person chose: not the ones that say `menu: false`. */
export function menuApps(): MenuApp[] {
    return registeredPlugins().flatMap((plugin) => {
        const page = plugin.app && plugin.app.menu !== false && appPageOf(plugin.app.id);
        return plugin.app && page ? [{ ...plugin.app, page, pages: plugin.sections!.map((section) => section.id) }] : [];
    });
}

/** The place an address names. `app-<package>` leads to that app's page under whatever name it stands (addresses.ts). */
export function sectionAt(sections: SectionDef[], address: string): SectionDef | undefined {
    const named = sections.find((section) => section.id === address);
    return named ?? (address.startsWith('app-') ? (appPageOf(address.slice('app-'.length)) ?? undefined) : undefined);
}

/** Whether the open place `address` is this page of the app, `page` being the name the app gave it. */
export function isPageOf(app: string, page: string, address: string): boolean {
    return address === addressOf(app, page) || (address === `app-${app}` && (appPageOf(app)?.own ?? page) === page);
}

/** Where an app means by the name of a page: its own page first, at the address the panel gave it. */
export function addressOf(app: string, page: string): string {
    return pluginOf(app)?.sections?.find((section) => (section.own ?? section.id) === page)?.id ?? page;
}

// The way from an app to the workshop (owner 19.12): a widget's «⋯» and an app's own page offer «Открыть в мастерской»
// for an app of one's own, «Сделать свою копию» for one from the catalog or built in (the copy opens in the workshop),
// as the app's card in «Мои» does (screens/plugins.tsx). Only the administrator changes apps: nobody else sees them.

import { useEffect, useState } from 'preact/hooks';

import { api, can, problemOf, sessionStore, type PackageView } from '../api';
import { tr } from '../i18n';
import { KEdit } from '../kit/icons';
import { IconButton } from '../kit/parts';
import { ask } from '../ui/confirm';
import { usePanel } from './context';
import { registeredPlugins } from './registry';

const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

/** The gateway's packages, asked once for every menu on the desk and again after half a minute. */
let cache: { at: number; list: Promise<PackageView[]> } | null = null;
function packages(): Promise<PackageView[]> {
    if (!cache || Date.now() - cache.at > 30_000) cache = { at: Date.now(), list: api.packages().then((view) => view.packages, () => []) };
    return cache.list;
}

export interface WorkshopEntry {
    label: string;
    act: () => void;
    /** «Открыть в мастерской» for one's own app, «Сделать свою копию» for one from the catalog. */
    kind: 'open' | 'copy';
}

/** A panel plugin's id (`package.p-…` for a package's part) as the package's own. */
const packageId = (plugin: string): string => (plugin.startsWith('package.') ? plugin.slice('package.'.length) : plugin);

/** The plugin whose page a section is: an app's own page leads to its workshop. */
export function pluginOfSection(section: string | undefined): string | undefined {
    if (!section) return undefined;
    return registeredPlugins().find((plugin) => plugin.sections?.some((entry) => entry.id === section))?.id;
}

/** «Открыть в мастерской» or «Сделать свою копию» for the package behind a widget or a page; none for the others. */
export function useWorkshopEntry(plugin: string | undefined): WorkshopEntry | null {
    const panel = usePanel();
    const admin = isAdmin();
    const [view, setView] = useState<PackageView | null>(null);
    useEffect(() => {
        if (!plugin || !admin) return;
        let alive = true;
        const id = packageId(plugin);
        void packages().then((list) => alive && setView(list.find((entry) => entry.id === id) ?? null));
        return () => {
            alive = false;
        };
    }, [plugin, admin]);
    if (!view || !admin) return null;
    const kind = view.kind ?? 'plugin';
    if (kind !== 'plugin' && kind !== 'theme') return null;
    const origin = view.origin ?? (view.source === 'catalog' ? 'catalog' : 'user');
    if (view.editable ?? origin === 'user') return { label: tr.plugins.openWorkshop, kind: 'open', act: () => panel.go('skills', 'workshop', view.id) };
    if (origin !== 'bundled' && origin !== 'catalog') return null;
    return {
        label: tr.plugins.fork,
        kind: 'copy',
        act: () =>
            void (async () => {
                const yes = await ask({ title: tr.plugins.forkAsk(view.title), text: tr.plugins.forkAskText, ok: tr.plugins.fork });
                if (!yes) return;
                try {
                    const copy = await api.forkPackage(view.id);
                    cache = null;
                    panel.go('skills', 'workshop', copy.id);
                } catch (e) {
                    await ask({ title: tr.plugins.forkFailed, text: problemOf(e), ok: tr.plugins.forkFailedOk });
                }
            })(),
    };
}

/** On an app's own page, by the search: a pencil to its workshop (or to a copy of it). */
export function WorkshopEntryButton({ plugin }: { plugin: string | undefined }) {
    const entry = useWorkshopEntry(plugin);
    if (!entry) return null;
    return <IconButton label={entry.label} title={entry.label} icon={KEdit} onClick={entry.act} />;
}

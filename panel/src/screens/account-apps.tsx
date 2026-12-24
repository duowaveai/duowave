// The apps that sign in to a service with the person's own account (`connects` of their manifests), in the window of
// that service in «Подключения» (docs/plans/duogram-page.md, «The way in»): Telegram's bot and DuoGram stand side by
// side. The app is installed and removed where every other one is, here is only the way to it.

import { useEffect, useState } from 'preact/hooks';

import { type CatalogEntry, type PackageView, api } from '../api';
import { tr } from '../i18n';
import { Button, Row } from '../kit/parts';
import { usePanel } from '../shell/context';
import { openCube } from '../shell/cube';
import { appPageOf } from '../shell/sections';
import { WinSection } from '../ui/sheet';
import { AppTile } from './apps-list';
import { canManage, useCatalog } from './catalog';

interface AccountApp {
    id: string;
    title: string;
    about?: string;
    image?: string | null;
    here: boolean;
}

/** The first sentence of what an app says of itself: a row has room for one. */
const firstSentence = (text?: string | null): string | undefined => text?.match(/^.*?[.!?](?=\s|$)/)?.[0] ?? text ?? undefined;

/** Those installed first, by the hub's own list; then what the catalog has for whoever may install it. */
export function accountAppsOf(service: string, catalog: CatalogEntry[], installed: PackageView[]): AccountApp[] {
    const cards = catalog.filter((entry) => entry.connects?.includes(service));
    const here = installed.filter((app) => app.connects?.includes(service) || cards.some((entry) => entry.id === app.id));
    const rows = here.map((app) => {
        const image = cards.find((entry) => entry.id === app.id)?.preview?.image;
        return { id: app.id, title: app.title, about: firstSentence(app.description), image, here: true };
    });
    for (const entry of cards) {
        if (rows.some((row) => row.id === entry.id) || !canManage(entry.kind)) continue;
        rows.push({ id: entry.id, title: entry.title, about: firstSentence(entry.description), image: entry.preview?.image, here: false });
    }
    return rows;
}

export function AccountApps({ service, note }: { service: string; note?: string }) {
    const panel = usePanel();
    const { view } = useCatalog();
    const [installed, setInstalled] = useState<PackageView[]>([]);
    useEffect(() => {
        let alive = true;
        api.packages()
            .then((read) => alive && setInstalled(read.packages))
            .catch(() => undefined);
        return () => void (alive = false);
    }, [panel.version]);
    const apps = accountAppsOf(service, view?.packages ?? [], installed);
    if (apps.length === 0) return null;
    const open = (app: AccountApp) => {
        const page = app.here ? appPageOf(app.id) : null;
        if (page) panel.go(page.id);
        else openCube(app.here ? 'mine' : 'catalog', app.id);
    };
    return (
        <>
            <WinSection title={tr.connectors.ownAccount} group>
                {apps.map((app) => (
                    <Row
                        key={app.id}
                        icon={<AppTile id={app.id} title={app.title} image={app.image} />}
                        title={app.title}
                        sub={app.about}
                        end={<Button onClick={() => open(app)}>{app.here ? tr.magicplace.open : tr.magicplace.install}</Button>}
                    />
                ))}
            </WinSection>
            {note && <p class="k-small">{note}</p>}
        </>
    );
}

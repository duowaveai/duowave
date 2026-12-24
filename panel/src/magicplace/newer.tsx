// What waits for a newer DuoWave than the hub's (docs/plans/connections.md, «Cards for a newer DuoWave»): why it does
// not go in, in one line, and «Обновить DuoWave» once the hub itself is offered a version that is new enough.

import type { CatalogEntry } from '../api';
import { tr } from '../i18n';
import { Button, type ButtonKind } from '../kit/parts';
import { usePanel } from '../shell/context';
import { notOlder } from '../update-offer';
import { useHubOffered } from '../updates';

/** Why a package does not go in here; null: it does, or the hub did not say. */
export const whyNot = (entry?: Pick<CatalogEntry, 'needsGateway' | 'reason'> | null): string | null =>
    entry?.needsGateway ? tr.magicplace.needsNewer(entry.needsGateway) : (entry?.reason ?? null);

/** «Обновить DuoWave»: only when an update to the version that is needed is out, and for who may start it. */
export function UpdateHub({ needs, kind }: { needs?: string | null; kind?: ButtonKind }) {
    const panel = usePanel();
    const offered = useHubOffered();
    if (!needs || !offered || !notOlder(offered, needs)) return null;
    return (
        <Button kind={kind} onClick={() => panel.go('settings', 'updates')}>
            {tr.magicplace.updateHub}
        </Button>
    );
}

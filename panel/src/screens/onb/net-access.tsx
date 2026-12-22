// What keeps this computer off the home network, where a speaker, a phone or a hub is looked for (owner 19.12). The
// rows are the gateway's own (`/api/v1/permissions`), per system, as on the step «Доступы»:
// - macOS: «Local Network», asked once by the system; turned off, only System Settings brings it back (the guide
//   window beside them);
// - Windows: the firewall (one UAC window) and a network marked public (its settings);
// - Linux: ufw or firewalld turned on (one password window, the home networks only).
// Nothing shows while the network is open, or on a server.

import type { PermissionItem } from '../../api';
import { PermissionRows, actionable, needs, usePermissions } from '../../ui/permissions';

/** Everything that keeps the home network out. */
const NETWORK_ITEMS: PermissionItem[] = ['localNetwork', 'firewall', 'networkProfile'];

/** What keeps out only what comes in: a phone calls this computer, macOS asks only about what goes out. */
const INCOMING_ITEMS: PermissionItem[] = ['firewall', 'networkProfile'];

function blocking(view: ReturnType<typeof usePermissions>['view'], incoming: boolean): PermissionItem[] {
    const items = incoming ? INCOMING_ITEMS : NETWORK_ITEMS;
    return view && actionable(view) ? view.items.filter((row) => items.includes(row.item) && needs(row)).map((row) => row.item) : [];
}

/** The rows of what still keeps the network out; none, nothing to show. */
export function NetworkAccess({ incoming = false, pictures = true }: { incoming?: boolean; pictures?: boolean }) {
    const perms = usePermissions(true);
    const items = blocking(perms.view, incoming);
    if (items.length === 0) return null;
    return <PermissionRows perms={perms} items={items} look="onb" pictures={pictures} />;
}

/** Whether something keeps the network out now, for a line that would say the opposite. */
export function useNetworkBlocked(incoming = false): boolean {
    return blocking(usePermissions(true).view, incoming).length > 0;
}

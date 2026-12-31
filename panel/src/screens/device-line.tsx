// The line about a device under the character (docs/plans/one-interface-devices.md, board `DevTurbo`): «Мак в кабинете спит».

import { useHome, useOwnHealth } from '../home-devices';
import { tr } from '../i18n';
import { usePanel } from '../shell/context';
import { LocalNetworkLine } from '../ui/local-network-banner';
import { openDevice, shortName, troubledDevice } from './device-parts';

/** Only with a second device, never about this computer; pressed, it opens that device's page. */
export function DeviceLine() {
    const panel = usePanel();
    const { view, mine } = useHome();
    const own = useOwnHealth();
    // macOS keeps this computer off the home network: said first, it is why the others look offline. Only when the home
    // has another device: a computer alone needs no home network (owner's hand check 01.12).
    const blocked = (own ?? panel.health)?.placement?.localNetwork === 'blocked';
    const others = (view?.devices ?? []).some((entry) => entry.id !== mine?.id);
    if (blocked && others) return <LocalNetworkLine blocked />;
    const device = troubledDevice(view, mine?.id);
    if (!device) return null;
    const name = shortName(device);
    const words = device.state === 'asleep' ? tr.device.lineAsleep(name) : tr.device.lineOffline(name);
    return (
        <button type="button" class="k-dev-line" title={words} onClick={() => openDevice(panel, device.id)}>
            <span class="k-dot is-warn" aria-hidden="true" />
            {words}
        </button>
    );
}

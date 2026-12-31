// The devices of the home as rows of the settings' list (docs/plans/hub-and-devices.md, «The list and the pages»): the one
// the person sits at first, then as the hub gives them, each with a line that says what it is; «Добавить» last.

import type { HomeDevice } from '../../api';
import { pairOf } from '../../device-word';
import { deviceStateWords, deviceTitle, deviceWord, useHome, useOwnHealth } from '../../home-devices';
import { THIS, listedDevices } from '../../home-model';
import { tr } from '../../i18n';
import type { FrameNavEntry } from '../../kit/frame';
import { KComputer, KPlus } from '../../kit/icons';
import { Badge } from '../../kit/parts';
import { VIA } from '../../via';
import { DeviceIcon, deviceIcon, deviceTone } from '../device-parts';
import { ADD, addable, speakerTitle, useWaitingSpeakers } from '../devices';

/** The rows' ids in the list: `devices/<the device's id>`. */
export const DEVICE = 'devices/';

/** What a device is, under its name: «Этот Мак, помогает хабу». A home with one device knows no «хаб» and no «Турбо». */
export function deviceLine(device: HomeDevice, mine: boolean, several: boolean): string | undefined {
    const t = tr.where.lines;
    const word = deviceWord(device, mine);
    const hub = device.roles.includes('centre');
    const helps = device.roles.includes('turbo');
    if (mine) {
        const computer = word === 'mac' || word === 'computer';
        return several && computer && hub ? pairOf(t.hereHub, word) : several && computer && helps ? pairOf(t.hereHelps, word) : t.here[word];
    }
    if (device.relay) return t.relay;
    if (hub) return several ? t.farHub : undefined;
    if (word === 'speaker') return t.hears;
    return helps ? t.farHelps : word === 'phone' ? t.farPhone : undefined;
}

/** `trouble`: what does not work on this computer, a dot on its row. */
export function useDeviceRows(trouble?: string): FrameNavEntry[] {
    const { view, mine, several } = useHome();
    const own = useOwnHealth();
    const waiting = useWaitingSpeakers(view);
    const may = addable();
    const t = tr.where;
    const dot = (said: string) => ({ said, end: <Badge dot label={said} /> });
    const rows: FrameNavEntry[] = listedDevices(view, mine?.id).map((device) => {
        const here = device.id === mine?.id;
        // A phone in a pocket is off the line most of the day: that is no trouble.
        const away = !here && device.kind !== 'phone' && deviceTone(device) !== 'ok';
        return {
            id: `${DEVICE}${device.id}`,
            title: deviceTitle(device),
            icon: deviceIcon(device, here),
            picture: <DeviceIcon device={device} mine={here} size={18} />,
            sub: deviceLine(device, here, several),
            mark: device.roles.includes('centre') ? t.hub : undefined,
            ...(here && trouble ? dot(trouble) : away ? dot(deviceStateWords(device)) : undefined),
        };
    });
    // Through the pass this computer's own page is there whatever the home answers: an older hub has no list of devices.
    if (!mine && VIA)
        rows.unshift({
            id: `${DEVICE}${THIS}`,
            title: own?.gateway?.name ?? tr.one.thisComputer,
            icon: KComputer,
            sub: own?.gateway?.name ? tr.one.thisComputer : undefined,
            ...(trouble ? dot(trouble) : undefined),
        });
    for (const station of waiting) {
        const said = station.status === 'pending' ? tr.setHome.stationPending : tr.setHome.stationBlocked;
        const device: HomeDevice = { id: `station:${station.device}`, kind: 'station', name: station.name, roles: [], hears: false, state: 'unknown', copy: false };
        rows.push({ id: `${DEVICE}${device.id}`, title: speakerTitle(station), icon: deviceIcon(device, false), sub: said, ...dot(said) });
    }
    if (may.station || may.computer || may.phone) rows.push({ id: `${DEVICE}${ADD}`, title: t.add, icon: KPlus, quiet: true });
    return rows;
}

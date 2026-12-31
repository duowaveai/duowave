// What «Обновления» and the strip say of a device (docs/plans/hub-and-devices.md, stage 6): its name, who it is, and one
// line of what happens with it. Which case it is: home-updates.ts.

import type { HomeDevices, HomeUpdateDevice, HomeUpdates } from '../api';
import { type DeviceWord, pairOf, wordOf } from '../device-word';
import { deviceTitle } from '../home-devices';
import { giverOf, inTurn, sleeperOf } from '../home-updates';
import { formatList, tr } from '../i18n';
import { lower } from '../i18n/format';

export const wordOfRow = (row: HomeUpdateDevice): DeviceWord => wordOf({ kind: row.kind === 'speaker' ? 'station' : row.kind, os: row.os });

/** As everywhere at home: by the list of devices; one that is not in it, by what the hub calls it. */
export function rowName(row: HomeUpdateDevice, home: HomeDevices | undefined): string {
    const device = home?.devices.find((entry) => entry.id === row.id);
    if (device) return deviceTitle(device);
    return row.kind !== 'speaker' ? row.name : row.name ? tr.devices.stationNamed(row.name) : tr.stations.speaker;
}

/** «Мак в кабинете и колонка «Кухня»». */
export function rowNames(rows: HomeUpdateDevice[], home: HomeDevices | undefined): string {
    return formatList(rows.map((row, at) => (row.kind === 'speaker' && at > 0 ? lower(rowName(row, home)) : rowName(row, home))));
}

/** What a device does now, for its row and for the strip; undefined: there is nothing to say. */
export function doingLine(row: HomeUpdateDevice, view: HomeUpdates): string | undefined {
    const t = tr.updates;
    if (row.trial) return t.tries;
    const giver = giverOf(row, view);
    switch (row.state) {
        case 'going':
            if (row.stage === 'send') return giver ? pairOf(t.sends, wordOfRow(giver)) : t.installs;
            return row.stage === 'install' ? t.installs : row.stage === 'restart' ? t.restarts : t.downloads;
        case 'waits': {
            const sleeper = sleeperOf(row, view);
            return sleeper ? pairOf(t.waitsFor, wordOfRow(sleeper)) : t.waits;
        }
        case 'new':
            return turnLine(row, view);
        case 'done':
            return t.done;
        case 'failed':
            return t.failed;
        case 'asleep':
            return row.later ? t.sleepsLater : t.sleeps;
        case 'hand':
            return row.why;
        case 'unknown':
            return t.unknown;
        default:
            return undefined;
    }
}

/** «Первым, скачает новую версию», «Следом, возьмёт новую версию у Мака». */
function turnLine(row: HomeUpdateDevice, view: HomeUpdates): string {
    const t = tr.updates;
    const sleeper = sleeperOf(row, view);
    if (sleeper) return pairOf(t.waitsFor, wordOfRow(sleeper));
    const order = inTurn(view);
    const first = order.length > 1 && order[0] === row;
    const words = order.length < 2 ? t.only : first ? t.first : t.next;
    const giver = giverOf(row, view);
    if (giver) return pairOf(words, wordOfRow(giver));
    return first && row.kind === 'speaker' ? t.first.speaker : words.itself;
}

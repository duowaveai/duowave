// Which device's window is open (docs/plans/one-interface-devices.md, stage D3; the owner's decision «2 окно»): a
// device opens as a window in the middle, over the place the person is at, from any place of the panel: the list of
// devices, the line about a device under the character, the mark of this computer at the top. The address
// `#/settings/devices/<id>` opens the list with that window, so old links, notices and the search keep working; the
// old `?view=` picks the nearest sub-window. One host draws the window, mounted once by the shell.

import { useEffect, useState } from 'preact/hooks';

import type { HomeDevice, HomeDevices, Station } from '../api';
import { useHomeDevices, useOwnHealth, useThisDevice } from '../home-devices';
import { tr } from '../i18n';
import { Note, SkeletonRows } from '../kit/parts';
import { usePanel } from '../shell/context';
import { LocalNetworkLine } from '../ui/local-network-banner';
import { Sheet } from '../ui/sheet';

import '../kit/areas/devices.css';
import { VIA } from '../via';
import { HubWindow } from './device-hub';
import { shortName, troubledDevice } from './device-parts';
import { SpeakerWindow } from './device-speaker';
import { ThisWindow } from './device-this';
import { TurboWindow } from './device-turbo';

/** The id of the window «Этот компьютер» on a second computer: it opens even before the home's list is read. */
export const THIS = 'this';

interface Opened {
    id: string;
    /** A sub-window to open at once: `?view=` of an old link, a row's name. */
    sub?: string;
    /** Called when the window closes: the list puts its address back. */
    onClose?: () => void;
}

let opened: Opened | null = null;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** Open a device's window over the current place. */
export function openDevice(id: string, options: { sub?: string; onClose?: () => void } = {}): void {
    opened = { id, ...options };
    tell();
}

/** Close the device's window that is open. */
export function closeDevice(): void {
    const was = opened;
    opened = null;
    tell();
    was?.onClose?.();
}

export function useOpenedDevice(): Opened | null {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((tick) => tick + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return opened;
}

/** The old `?view=` of a device's page («overview», «room», «device», «computer», «homes») as the nearest sub-window. */
export function subOfView(view: string | undefined): string | undefined {
    switch (view) {
        case 'device':
            return 'mem';
        case 'homes':
            return 'homes';
        default:
            return undefined;
    }
}

/** The window of the device asked, over any place; mounted once by the shell. */
export function DeviceWindowHost() {
    const asked = useOpenedDevice();
    if (!asked) return null;
    return <DeviceWindowOf key={asked.id} id={asked.id} sub={asked.sub} />;
}

function DeviceWindowOf({ id, sub }: { id: string; sub?: string }) {
    const panel = usePanel();
    const { view, older, error } = useHomeDevices();
    const own = useOwnHealth();
    const mine = useThisDevice(view, own ?? panel.health);
    const t = tr.device;
    if (id === THIS) return <ThisWindow device={mine} devices={view} sub={sub} onClose={closeDevice} />;
    const device = view?.devices.find((entry) => entry.id === id) ?? waitingSpeaker(id, panel.stations);
    if (!view || !device)
        return (
            <Sheet title={tr.devices.pageTitle} onClose={closeDevice}>
                {older ? <Note>{tr.devices.older}</Note> : error ? <Note tone="danger">{error}</Note> : view ? <Note>{t.gone}</Note> : <SkeletonRows rows={4} icon label={t.reading} />}
            </Sheet>
        );
    return <DeviceWindow device={device} devices={view} mine={mine?.id === device.id} sub={sub} />;
}

/**
 * A speaker that asked the hub and is not in the home's list (waiting for a yes, or kept out): its window by its
 * record, so that «Разрешить» and «Не пускать» stand in the window, as for every device.
 */
function waitingSpeaker(id: string, stations: Station[] | null): HomeDevice | undefined {
    if (!id.startsWith('station:')) return undefined;
    const station = (stations ?? []).find((entry) => `station:${entry.device}` === id && entry.status !== 'approved');
    if (!station) return undefined;
    return { id, kind: 'station', name: station.name, roles: [], hears: false, state: 'unknown', copy: false, device: station.device };
}

/** The filling by the kind of the device: the hub on a computer, a speaker, a Turbo, or this computer on itself. */
function DeviceWindow({ device, devices, mine, sub }: { device: HomeDevice; devices: HomeDevices; mine: boolean; sub?: string }) {
    const centre = device.roles.includes('centre');
    if (device.kind === 'station') return <SpeakerWindow device={device} devices={devices} centre={centre} sub={sub} onClose={closeDevice} />;
    if (centre) return <HubWindow device={device} devices={devices} mine={mine} sub={sub} onClose={closeDevice} onOpen={(next) => openDevice(next)} />;
    // This computer, a Turbo, seen through the pass (a second computer): its own window, with its own things.
    if (mine && VIA) return <ThisWindow device={device} devices={devices} sub={sub} onClose={closeDevice} />;
    return <TurboWindow device={device} devices={devices} sub={sub} onClose={closeDevice} />;
}

/**
 * The line about a device under the character (board `DevTurbo`, the note «noteDevWindow»): «Мак в кабинете спит».
 * Only with a second device, never about this computer; pressed, it opens that device's window.
 */
export function DeviceLine() {
    const panel = usePanel();
    const { view } = useHomeDevices();
    const own = useOwnHealth();
    const mine = useThisDevice(view, own ?? panel.health);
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
        <button type="button" class="k-dev-line" title={words} onClick={() => openDevice(device.id)}>
            <span class="k-dot is-warn" aria-hidden="true" />
            {words}
        </button>
    );
}

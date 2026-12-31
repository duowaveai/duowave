// The page of one device (docs/plans/hub-and-devices.md, «The list and the pages»): `#/settings/devices/<id>`, or a name an
// address may use when it does not know the id (`this`, `hub`, `speaker`; home-model.ts). The body goes by the kind of the
// device, never by where the hub is: a computer, a speaker, a phone, the relay. `?view=` opens one of the page's windows
// at once; `#/settings/devices/add?kind=<computer|station|phone|server>` is «Добавить устройство».

import { useEffect } from 'preact/hooks';

import { can, type HomeDevice, type Station } from '../../api';
import { useHelpers } from '../../helpers';
import { LOCAL_HOST } from '../../local-host';
import { useHome } from '../../home-devices';
import { SPEAKER, THIS, askedDevice } from '../../home-model';
import { tr } from '../../i18n';
import { Note, SkeletonRows } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { VIA } from '../../via';
import { ComputerPage } from '../device-computer';
import { DevPage, helperOfDevice } from '../device-parts';
import { PhonePage, RelayPage } from '../device-phone';
import { SpeakerPage } from '../device-speaker';
import { ADD, AddDevicePage } from '../devices';
import { listensHere } from '../talk-parts';

/** The former `?view=` of a device's page: the tabs that are gone open the page itself, the rest name its window. */
export function windowOfView(view: string | undefined): string | undefined {
    if (view === 'device') return 'mem';
    return view === 'overview' || view === 'room' || view === 'computer' ? undefined : view || undefined;
}

export function DeviceSetPage() {
    const panel = usePanel();
    const { view, older, error, mine } = useHome();
    const item = panel.link.item ?? THIS;
    const id = askedDevice(item, view, mine?.id);
    // A name of the address gives way to the device's id, so the list lights its row and a copied address keeps leading here.
    useEffect(() => {
        if (id && id !== item) panel.openItem('settings', 'devices', id, panel.link.query, true);
    }, [id, item]);
    // «This device» in a browser that is on none of them: where such a browser's own things are, else the home.
    const nowhere = item === THIS && !!view && !mine && !VIA;
    useEffect(() => {
        if (!nowhere) return;
        if (listensHere() && can('station.view')) panel.openItem('settings', 'talk', null, {}, true);
        else panel.openItem('home', 'devices', null, {}, true);
    }, [nowhere]);
    // «The speaker» in a home that has none: the devices all together, where one is added.
    const noSpeaker = item === SPEAKER && !!view && !id;
    useEffect(() => {
        if (noSpeaker) panel.openItem('home', 'devices', null, {}, true);
    }, [noSpeaker]);
    if (item === ADD) return <AddDevicePage view={view} />;
    const sub = windowOfView(panel.link.query.view);
    const device = id ? (view?.devices.find((entry) => entry.id === id) ?? waitingSpeaker(id, panel.stations)) : undefined;
    if (device) return <PageOf key={device.id} device={device} mine={device.id === mine?.id} sub={sub} />;
    // Through the pass this computer's own page is there whatever the home answers; an older hub gives no list either.
    if (item === THIS && (VIA || (older && LOCAL_HOST))) return <ComputerPage mine sub={sub} />;
    return (
        <DevPage title={tr.one.pages.devices.title}>
            {older ? (
                <Note>{tr.devices.older}</Note>
            ) : error && !view ? (
                <Note tone="danger">{error}</Note>
            ) : view && !nowhere && !noSpeaker ? (
                <Note>{tr.device.gone}</Note>
            ) : (
                <SkeletonRows rows={4} icon label={tr.device.reading} />
            )}
        </DevPage>
    );
}

function PageOf({ device, mine, sub }: { device: HomeDevice; mine: boolean; sub?: string }) {
    const { view } = useHelpers();
    const helper = helperOfDevice(device, view);
    if (device.kind === 'station') return <SpeakerPage device={device} sub={sub} />;
    if (device.relay && helper) return <RelayPage device={device} helper={helper} sub={sub} />;
    if (device.kind === 'phone') return <PhonePage device={device} helper={helper} mine={mine} sub={sub} />;
    return <ComputerPage device={device} mine={mine} sub={sub} />;
}

/**
 * A speaker that asked the hub and is not in the home's list (waiting for a yes, or kept out): its page by its record, so
 * that «Разрешить» and «Не пускать» stand there, as for every device.
 */
function waitingSpeaker(id: string, stations: Station[] | null): HomeDevice | undefined {
    if (!id.startsWith('station:')) return undefined;
    const station = (stations ?? []).find((entry) => `station:${entry.device}` === id && entry.status !== 'approved');
    if (!station) return undefined;
    return { id, kind: 'station', name: station.name, roles: [], hears: false, state: 'unknown', copy: false, device: station.device };
}

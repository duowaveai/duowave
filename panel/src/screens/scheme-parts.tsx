// What the scheme of the home and its cards share (docs/plans/home-scheme.md): the home's data in one place, what a device
// does and who answers at a speaker, a circle's picture, its name and the line under it. The model without the DOM is
// scheme-model.ts, the picture home-scheme.tsx, the cards home-scheme-cards.tsx.

import type { CharacterView, HelpersView, HomeDevice, HomeDevices, PanelMode, RequestView, Station } from '../api';
import type { DeviceWord } from '../device-word';
import { deviceStateWords, deviceTitle, deviceWord, shortTitle } from '../home-devices';
import { formatList, tr } from '../i18n';
import { KCloud, KLink, KPlug, KSpeaker } from '../kit/icons';
import { MachineArt } from '../machines';
import { drawingOf, type StationDrawing, type StationStage } from '../stations';
import { sentence } from '../voice/talk-key';
import { ProviderMark } from './brain';
import { deviceTone, troubleTitle } from './device-parts';
import type { Rooms } from './room-card';
import { type Circle, type Doers, type Fall, type PhraseStep, type ServiceIn, awake, onlyInCalls, pictureOf, sleeps } from './scheme-model';
import { stationOf } from './stations';
import type { Connected, WorkNow } from './who-does';

export interface SchemeData {
    home: HomeDevices;
    /** The device the person sits at. */
    mine?: string;
    doers: Doers;
    /** The services that hear and speak, with their models: a step of a phrase names the model. */
    known: ServiceIn[];
    /** «Живой разговор» while it is on: whose model it is, and the words for it. */
    live?: ServiceIn & { words: string };
    /** «Кто что делает», as the cards of «Список» say it. */
    rows: WorkNow[];
    connected: Connected;
    view?: HelpersView;
    stations: Station[] | null;
    current: Station | null;
    rooms: Rooms | null;
    mode?: PanelMode;
    /** Who takes over the works of a device once it sleeps. */
    falls: (device: string) => Fall[];
}

/** «Что будет, если Мак уснёт»: the device that sleeps in the example, and who takes over. */
export interface Example {
    asleep: string;
    falls: Fall[];
}

/** A phrase whose way is shown: its steps stay as they were when it began. */
export interface PhraseWay {
    request: RequestView;
    steps: PhraseStep[];
    /** It goes on by itself. */
    plays: boolean;
}

export const WORKS = ['hearing', 'model', 'voice', 'works'] as const;
export type Work = (typeof WORKS)[number];

export const deviceOf = (data: SchemeData, id: string | undefined): HomeDevice | undefined => data.home.devices.find((device) => device.id === id);

export const devicesOf = (data: SchemeData, circle: Circle): HomeDevice[] => circle.devices.map((id) => deviceOf(data, id)).filter((device): device is HomeDevice => !!device);

export const wordFor = (data: SchemeData, device: HomeDevice): DeviceWord => deviceWord(device, device.id === data.mine);

/** The shared works a device does now. */
export const worksOf = (data: SchemeData, id: string): Work[] => WORKS.filter((work) => data.doers[work].devices.includes(id));

/** A speaker's record and its own picture: its model, colour, clock and sticker. */
export function speakerOf(data: SchemeData, device: HomeDevice): { station: Station | null; drawing: StationDrawing } {
    const station = stationOf(device, data.stations, data.current, device.id === data.home.centre);
    return { station, drawing: drawingOf(station?.look, station?.deviceModel ?? device.model) };
}

/** Who answers at a speaker: the character of its room, else the home's; the station's own Alice in her mode. */
export function whoAnswers(data: SchemeData, device: HomeDevice): { title: string; character?: CharacterView } | null {
    const { rooms, mode } = data;
    if (!rooms || device.kind !== 'station') return null;
    const room = rooms.rooms[device.device ?? ''];
    if ((room?.mode ?? mode) === 'relay') return { title: tr.wizard.alice };
    const id = room?.character ?? rooms.characters.active?.id;
    const character = rooms.characters.characters.find((entry) => entry.id === id);
    return character ? { title: character.title, character } : null;
}

// ─── The picture in a circle ─────────────────────────────────────

/** The width of a picture in the radiuses of its circle. A Mac mini is a wide low box, a phone stands by its height. */
const WIDTH: Record<ReturnType<typeof pictureOf>, number> = { laptop: 1.62, imac: 1.24, mini: 1.92, pc: 1.6, server: 1.5, iphone: 1.02, android: 1.02, phone: 1.02 };
const SPEAKER = 1.82;

/** Without a display to go dark a sleeping one steps back. */
const BLIND = new Set<ReturnType<typeof pictureOf>>(['mini', 'server']);

/** A device in a circle of the radius `r`: a speaker lives by `stage`, a sleeping computer has a dark display. */
export function DevicePicture({ device, data, r, asleep, stage = 'idle' }: { device: HomeDevice; data: SchemeData; r: number; asleep?: boolean; stage?: StationStage }) {
    const off = asleep ?? device.state === 'asleep';
    if (device.kind === 'station') {
        const { drawing } = speakerOf(data, device);
        const { Art, color, clock, sticker, drawn } = drawing;
        // The hub does not know this model yet: an outline, not a picture of another one.
        if (!drawn)
            return (
                <svg class="k-sch-unknown" width={r * 1.2} height={r} viewBox="0 0 60 50" aria-hidden="true">
                    <rect x="2" y="2" width="56" height="46" rx="14" />
                    <text x="30" y="33" text-anchor="middle">
                        ?
                    </text>
                </svg>
            );
        return (
            <span class={`k-sch-pic${off || sleeps(device) ? ' is-faded' : ''}`} style={{ width: `${r * SPEAKER}px` }} aria-hidden="true">
                <Art skin={color} clock={clock} sticker={sticker} ring="var(--k-accent)" stage={stage} offline={off || sleeps(device)} />
            </span>
        );
    }
    const machine = pictureOf(device);
    return (
        <span class={`k-sch-pic${(off && BLIND.has(machine)) || (!off && sleeps(device)) ? ' is-faded' : ''}`} style={{ width: `${r * WIDTH[machine]}px` }} aria-hidden="true">
            <MachineArt machine={machine} class="k-sch-machine" off={off} />
        </span>
    );
}

/** Where two or three devices of one circle stand, from its middle in its radiuses. */
const PLACES: Record<number, Array<[number, number]>> = {
    1: [[0, 0]],
    2: [
        [-0.32, -0.18],
        [0.32, 0.2],
    ],
    3: [
        [-0.42, -0.28],
        [0.44, -0.3],
        [0.02, 0.36],
    ],
};

/** Several devices in one circle: the first three of them. */
function GroupPicture({ devices, data, r }: { devices: HomeDevice[]; data: SchemeData; r: number }) {
    const seen = devices.slice(0, 3);
    return (
        <span class="k-sch-group" style={{ width: `${r * 2}px`, height: `${r * 2}px` }} aria-hidden="true">
            {seen.map((device, at) => {
                const [x, y] = PLACES[seen.length][at];
                return (
                    <span key={device.id} style={{ left: `${50 + x * 50}%`, top: `${50 + y * 50}%` }}>
                        <DevicePicture device={device} data={data} r={r * (seen.length > 2 ? 0.46 : 0.56)} />
                    </span>
                );
            })}
        </span>
    );
}

/** What stands in a circle: devices by their pictures, the rest by a plain sign. */
export function CirclePicture({ circle, data, r = circle.r, asleep, stage }: { circle: Circle; data: SchemeData; r?: number; asleep?: boolean; stage?: StationStage }) {
    const size = Math.round(r * 0.78);
    if (circle.kind === 'connections') return <KPlug size={size} />;
    if (circle.kind === 'yandex') return <KSpeaker size={size} />;
    if (circle.kind === 'relay') return <KLink size={Math.round(r)} />;
    if (circle.kind === 'service') return circle.service?.brand ? <ProviderMark brand={circle.service.brand} title={circle.service.title} big /> : <KCloud size={size} />;
    const devices = devicesOf(data, circle);
    if (devices.length > 1) return <GroupPicture devices={devices} data={data} r={r} />;
    return devices[0] ? <DevicePicture device={devices[0]} data={data} r={r} asleep={asleep} stage={stage} /> : null;
}

// ─── The words of a circle ───────────────────────────────────────

const sameName = (one: string, other: string | undefined): boolean => one.trim().toLowerCase() === other?.trim().toLowerCase();

/** «Распознаёт, озвучивает и выполняет задачи»; all four of them are too long a line for a circle. */
const doesWords = (works: Work[]): string => {
    const does = WORKS.filter((work) => works.includes(work));
    return does.length === WORKS.length ? tr.scheme.allWorks : sentence(formatList(does.map((work) => tr.scheme.short[work])));
};

/** «Почта, календарь и ещё 6». */
function namesLine(names: string[], most: number): string {
    return names.length > most ? tr.setMain.connectedMore(names.slice(0, most - 1).join(', '), names.length - most + 1) : formatList(names);
}

/** What a circle is called; `short`: a speaker by its own name, «Гостиная», where «Колонка «Гостиная»» has no room. */
export function nameOf(circle: Circle, data: SchemeData, short = false): string {
    const s = tr.scheme;
    if (circle.kind === 'service') return circle.service?.title || tr.hub.cloud;
    if (circle.kind === 'connections') return tr.one.pages.connections.title;
    if (circle.kind === 'yandex') return tr.setMain.whereYandex;
    if (circle.kind === 'relay') return tr.setHome.chipRelay;
    const devices = devicesOf(data, circle);
    if (circle.kind === 'device') return devices[0] ? (short ? shortTitle : deviceTitle)(devices[0]) : '';
    const words = circle.of === 'station' ? s.speakers : circle.of === 'computer' ? s.computers : circle.of === 'phone' ? s.phones : s.devices;
    return words(devices.length);
}

export interface Said {
    text?: string;
    /** Something waits for it: amber. */
    warn?: true;
}

/** What Yandex does now, or in the example. */
const yandexWorks = (data: SchemeData, example?: Example): Work[] => {
    const now = WORKS.filter((work) => data.doers[work].yandex);
    const then = (example?.falls ?? []).filter((fall) => fall.by === 'yandex' || fall.by === 'alice').map((fall) => fall.work);
    return [...new Set([...now, ...then])];
};

/** The line under a circle's name. */
export function saidOf(circle: Circle, data: SchemeData, example?: Example): Said {
    const s = tr.scheme;
    const hubSleeps = example?.asleep === data.home.centre;
    if (circle.kind === 'relay') return { text: s.yourServer };
    if (circle.kind === 'connections') return { text: namesLine(data.connected.names ?? [], 3) };
    if (circle.kind === 'service') {
        const more = (example?.falls ?? []).filter((fall) => sameName(circle.service?.title ?? '', fall.title)).map((fall) => fall.work);
        const works = [...(circle.does ?? []).filter((work) => work !== 'live'), ...more];
        return { text: works.length ? doesWords(works) : s.inCalls };
    }
    if (circle.kind === 'yandex') {
        if (hubSleeps) return { text: s.answers(tr.wizard.alice) };
        const works = yandexWorks(data, example);
        return { text: works.length ? doesWords(works) : s.spare };
    }
    const devices = devicesOf(data, circle);
    if (circle.kind === 'group') return groupSaid(circle, devices);
    const device = devices[0];
    if (!device) return {};
    if (example?.asleep === device.id) return { text: tr.device.asleep, warn: true };
    if (sleeps(device)) return { text: troubleTitle(device), warn: true };
    if (device.kind === 'phone') {
        if (hubSleeps) return { text: s.waitsHub };
        return { text: circle.out ? s.away : device.id === data.mine ? tr.where.lines.here.phone : tr.where.lines.farPhone };
    }
    if (!awake(device)) return { text: sentence(deviceStateWords(device)) };
    if (device.kind === 'station') {
        if (hubSleeps && !device.copy) return { text: s.answers(tr.wizard.alice) };
        const who = whoAnswers(data, device);
        return { text: who ? s.answers(who.title) : s.hears };
    }
    if (hubSleeps) return { text: s.waitsHub };
    const works = [...worksOf(data, device.id), ...(example?.falls ?? []).filter((fall) => fall.device === device.id).map((fall) => fall.work)];
    return { text: works.length ? doesWords(works) : device.roles.includes('turbo') ? s.helpsLater : circle.out ? s.away : undefined };
}

/** «Все на связи», «Один спит», «Одна не на связи»; phones come and go, so theirs is what they are for. */
function groupSaid(circle: Circle, devices: HomeDevice[]): Said {
    const s = tr.scheme;
    if (circle.out) return { text: s.away };
    if (circle.of === 'phone') return { text: tr.where.lines.farPhone };
    const missing = devices.filter(sleeps);
    if (missing.length === 0) return { text: s.allOnline };
    const asleep = missing.every((device) => device.state === 'asleep');
    return { text: asleep ? s.someAsleep(missing.length) : (circle.of === 'station' ? s.speakersOffline : s.computersOffline)(missing.length), warn: true };
}

/** The mark at a circle: green works or is on the line, grey is not needed now, amber is away, the moon sleeps. */
export type Mark = 'ok' | 'off' | 'warn' | 'moon';

export function markOf(circle: Circle, data: SchemeData, example?: Example): Mark {
    if (circle.kind === 'service' && onlyInCalls(circle.does) && !example?.falls.some((fall) => sameName(circle.service?.title ?? '', fall.title))) return 'off';
    if (circle.kind === 'service' || circle.kind === 'connections') return 'ok';
    if (circle.kind === 'yandex') return yandexWorks(data, example).length > 0 || example?.asleep === data.home.centre ? 'ok' : 'off';
    const marks = devicesOf(data, circle).map((device): Mark => {
        if (device.state === 'asleep' || device.id === example?.asleep) return 'moon';
        if (device.kind === 'phone') return awake(device) ? 'ok' : 'off';
        const tone = deviceTone(device);
        return tone === 'ok' ? 'ok' : tone === 'warn' ? 'warn' : 'off';
    });
    return (['ok', 'moon', 'warn', 'off'] as const).find((mark) => marks.includes(mark)) ?? 'off';
}

// The scheme of the home without the DOM (docs/plans/home-scheme.md): what the panel already knows of the home as circles,
// lines and what goes along them, what lights up for a press, and the steps of a phrase. scripts/panel-check.ts checks it;
// home-scheme.tsx draws it and puts the words on it.

import type { BrainView, HelpersView, HomeDevice, HomeDevices, RequestStep, RequestView, WhereRow } from '../api';
import { type FallInput, fallOf } from './turbo-model.ts';

// ─── What the scheme is made of ──────────────────────────────────

/** The works of the rows beside the picture; `talk` — who speaks in which room, in a home with several characters. */
export type SchemeWork = 'hearing' | 'model' | 'voice' | 'works' | 'talk';

/** What a service outside does for the home. */
export type ServiceWork = 'hearing' | 'model' | 'voice';

/** What a service outside does: a work of the home, or `live` — it hears and answers in calls, and only while one goes on. */
export type ServiceDoes = ServiceWork | 'live';

/** What leaves the home along a line: the text of a question or an answer, the sound of a voice, requests of the apps. */
export type Leaves = 'text' | 'sound' | 'requests';

/** What goes along a line at home, said on it while it goes. */
export type Goes = 'sound' | 'voice' | 'tasks' | 'text';

export type SchemeKind = 'station' | 'computer' | 'phone';

export interface ServiceIn {
    title: string;
    brand?: string;
    /** The models of it that the home asks: a step of a phrase names its model, not the service. */
    models?: string[];
}

/** Who does a work now: devices of the home by their ids, services by their names, Yandex. An empty one — nobody. */
export interface Doer {
    devices: string[];
    services: ServiceIn[];
    yandex: boolean;
}

export type Doers = Record<Exclude<SchemeWork, 'talk'>, Doer>;

const doer = (made: Partial<Doer>): Doer => ({ devices: [], services: [], yandex: false, ...made });

export interface SchemeInput {
    home: HomeDevices;
    doers: Doers;
    /** The service of «Живой разговор», while it is on. */
    live?: ServiceIn;
    /** What is connected from outside, by name. */
    connected: string[];
    /** Yandex may answer in place of the hub at a speaker: its mode lets it. */
    yandex: boolean;
    /** The place given to the picture, in pixels. */
    width: number;
}

export interface Circle {
    key: string;
    kind: 'device' | 'group' | 'service' | 'connections' | 'yandex' | 'relay';
    x: number;
    y: number;
    r: number;
    /** The width of the words, and on which side of the circle they stand. */
    w: number;
    words: 'above' | 'below';
    /** A device's id, or those of a group; for the rest none. */
    devices: string[];
    /** What kind its devices are of; none when they are of several. */
    of?: SchemeKind;
    /** Its devices are not at home. */
    out?: true;
    service?: ServiceIn;
    does?: ServiceDoes[];
}

export interface Line {
    key: string;
    from: string;
    to: string;
    /** Whose card a press on the line opens. */
    who: string;
    /** Works now, comes in when it is needed, waits for a device that sleeps. */
    state: 'now' | 'spare' | 'waits';
    leaves?: Leaves[];
    /** Drawn only while its speaker or its service is looked at. */
    quiet?: boolean;
}

export interface Scheme {
    /** The wall stands to the right of the home, or lies under it on a phone. */
    tall: boolean;
    w: number;
    h: number;
    wall: number;
    hub: string;
    circles: Circle[];
    lines: Line[];
    rings: Array<{ r: number; o: number }>;
    add: { x: number; y: number; r: number };
    /** The part of the wall left open for the home's relay. */
    gap?: [number, number];
}

/** Under this width the picture is the phone's one. */
export const WIDE = 696;

/** The card stands beside the picture from this width of the section on; under it, below the picture. */
export const BESIDE = 1000;

const kindOf = (device: HomeDevice): SchemeKind => (device.kind === 'station' ? 'station' : device.kind === 'phone' ? 'phone' : 'computer');

/** On the line, as far as the hub knows. */
export const awake = (device: HomeDevice): boolean => device.state === 'online' || device.state === 'reconnecting';

/** A computer or a speaker that sleeps or is away: what it does waits for it. A phone in a pocket is no trouble. */
export const sleeps = (device: HomeDevice): boolean => device.kind !== 'phone' && (device.state === 'asleep' || device.state === 'offline');

/** A device that is not at home now: it came to the hub from outside, or it is a server of one's own somewhere else. */
export const outside = (device: HomeDevice): boolean => device.kind === 'server' || (!!device.outside && awake(device));

/** Its line goes by the home's relay. */
const byRelay = (device: HomeDevice): boolean => device.outside === 'relay';

/** Which picture a computer or a phone has (machines/index.tsx) by what the hub knows of it; a speaker has its model's. */
export function pictureOf(device: HomeDevice): 'laptop' | 'imac' | 'mini' | 'pc' | 'server' | 'iphone' | 'android' | 'phone' {
    if (device.kind === 'phone') return device.os === 'ios' ? 'iphone' : device.os === 'android' ? 'android' : 'phone';
    if (device.kind === 'server' || device.kind === 'cloud') return 'server';
    if (device.form === 'laptop' || device.form === 'imac' || device.form === 'mini' || device.form === 'pc') return device.form;
    return device.os === 'mac' ? 'laptop' : 'pc';
}

/** What the scheme shows as devices: the home's relay stands on the wall, a cloud of one's own is a service. */
const shown = (home: HomeDevices): HomeDevice[] => home.devices.filter((device) => !device.relay && device.kind !== 'cloud');

/** The key of the circle a device stands in: its own, or its kind's when they are gathered. */
export function circleOf(scheme: Scheme, device: string | undefined): Circle | undefined {
    return device === undefined ? undefined : scheme.circles.find((circle) => (circle.kind === 'device' || circle.kind === 'group' || circle.kind === 'relay') && circle.devices.includes(device));
}

/** The services outside, one circle for each: one that does two works does them under one name. */
export function servicesOf(doers: Doers, live?: ServiceIn): Array<{ service: ServiceIn; does: ServiceDoes[] }> {
    const found: Array<{ service: ServiceIn; does: ServiceDoes[] }> = [];
    for (const work of ['model', 'hearing', 'voice'] as const)
        for (const service of doers[work].services) {
            const same = found.find((entry) => sameName(entry.service.title, service.title));
            if (!same) found.push({ service, does: [work] });
            else {
                if (!same.does.includes(work)) same.does.push(work);
                same.service = { ...service, ...same.service };
            }
        }
    if (live) {
        const same = found.find((entry) => sameName(entry.service.title, live.title));
        const named = { title: live.title, ...(live.brand ? { brand: live.brand } : {}) };
        if (!same) found.push({ service: named, does: ['live'] });
        else {
            same.does.push('live');
            same.service = { ...named, ...same.service };
        }
    }
    return found;
}

const sameName = (one: string, other: string): boolean => one.trim().toLowerCase() === other.trim().toLowerCase();

/**
 * What leaves the home to a service: a cloud that hears gets the sound, one that thinks or speaks gets the text. What a
 * call gives it is not of now: the card says it.
 */
export function leavesFor(does: ServiceDoes[]): Leaves[] {
    const out: Leaves[] = [];
    if (does.includes('hearing')) out.push('sound');
    if (does.includes('model') || does.includes('voice')) out.push('text');
    return out;
}

// ─── Where everything stands ─────────────────────────────────────

interface Spot {
    x: number;
    y: number;
    r: number;
    w: number;
    words: 'above' | 'below';
}

const spot = (x: number, y: number, r: number, w: number, words: 'above' | 'below'): Spot => ({ x, y, r, w, words });

const RINGS = [
    { r: 214, o: 0.4 },
    { r: 174, o: 0.55 },
    { r: 134, o: 0.75 },
    { r: 94, o: 1 },
];
const RINGS_TALL = [
    { r: 156, o: 0.4 },
    { r: 122, o: 0.6 },
    { r: 88, o: 0.8 },
    { r: 66, o: 1 },
];

/** Up to so many devices beside the hub stand one by one on a wide picture. */
const ONE_BY_ONE = 6;

/** From one row beyond the wall to the next on a phone: a circle and a name with two lines under it. */
const ROW = 112;

/** The same in the column beyond the wall of a wide picture, where it is full. */
const COLUMN = 96;

/** A circle at home before it has its place: a device, or several of a kind. */
interface Guest {
    kind: SchemeKind;
    devices: HomeDevice[];
}

/** The devices beside the hub: one by one, or a kind in one circle. */
function guestsOf(devices: HomeDevice[], gather: boolean): Guest[] {
    if (!gather) return devices.map((device) => ({ kind: kindOf(device), devices: [device] }));
    return (['computer', 'phone', 'station'] as const).flatMap((kind) => {
        const of = devices.filter((device) => kindOf(device) === kind);
        return of.length ? [{ kind, devices: of }] : [];
    });
}

/**
 * Computers go above from the left, phones above from the right, speakers below and to the left, so a device keeps its
 * place when another one comes. `places` stand in that order: the ones above from the left, then the ones below.
 */
function seat(guests: Guest[], above: Spot[], below: Spot[]): Map<Guest, Spot> {
    const taken = new Map<Guest, Spot>();
    const free = (spots: Spot[]): Spot | undefined => spots.find((one) => ![...taken.values()].includes(one));
    const order: Record<SchemeKind, Spot[]> = {
        computer: [...above, ...[...below].reverse()],
        phone: [...[...above].reverse(), ...[...below].reverse()],
        station: [...below, ...[...above].reverse()],
    };
    for (const kind of ['computer', 'station', 'phone'] as const)
        for (const guest of guests.filter((entry) => entry.kind === kind)) {
            const place = free(order[kind]);
            if (place) taken.set(guest, place);
        }
    return taken;
}

/** The middles of `count` circles of one column or row between `from` and `to`; one alone stands in the middle. */
function spread(count: number, from: number, to: number): number[] {
    if (count === 1) return [Math.round((from + to) / 2)];
    return Array.from({ length: count }, (_, at) => Math.round(from + ((to - from) * at) / (count - 1)));
}

/**
 * The scheme of a home. One device has none: `null`. The picture is 696 by 568 with the wall on the right; on a phone it
 * takes the width it is given, the wall lies across it, and a kind with several devices stands in one circle.
 */
export function schemeOf(input: SchemeInput): Scheme | null {
    const { home, connected } = input;
    const devices = shown(home);
    const hub = devices.find((device) => device.id === home.centre);
    if (!hub || devices.length < 2) return null;
    const tall = input.width < WIDE;
    const relay = home.devices.find((device) => device.relay);
    const others = devices.filter((device) => device !== hub);
    const away = others.filter(outside);
    const inside = others.filter((device) => !away.includes(device));
    const services = servicesOf(input.doers, input.live);
    const speakers = devices.filter((device) => device.kind === 'station');
    const yandexDoes = (['hearing', 'model', 'voice'] as const).filter((work) => input.doers[work].yandex);
    const yandexWorks = yandexDoes.length > 0;
    const yandex = speakers.length > 0 && (input.yandex || yandexWorks);
    // On a phone what is out stands in the same row as the services; on a wide picture it has a place of its own.
    const beyond = services.length + (connected.length > 0 ? 1 : 0) + (yandex ? 1 : 0) + (tall && away.length > 0 ? 1 : 0);

    const circles: Circle[] = [];
    const lines: Line[] = [];
    const add = (key: string, kind: Circle['kind'], at: Spot, rest: Partial<Circle> = {}): Circle => {
        const circle: Circle = { key, kind, ...at, devices: [], ...rest };
        circles.push(circle);
        return circle;
    };

    // ── At home ──
    const kinds = new Set(inside.map(kindOf));
    const gather = tall ? inside.length > kinds.size : inside.length > ONE_BY_ONE;
    const guests = guestsOf(inside, gather);
    const large = tall ? guests.length > 2 || gather : inside.length > 2 || away.length > 0 || !!relay;
    let at: { hub: Spot; above: Spot[]; below: Spot[]; add: Spot; spareAdd?: Spot };
    let w = WIDE;
    let h = 568;
    let wall = 486;
    if (tall) {
        w = input.width;
        const left = Math.round(w * 0.173);
        const right = w - left;
        const words = Math.min(150, Math.round(w / 3) + 3);
        wall = large ? 340 : 304;
        at = large
            ? {
                  hub: spot(Math.round(w / 2), 172, 44, words + 14, 'above'),
                  above: [spot(left, 94, 35, words, 'below'), spot(right, 94, 35, words, 'below')],
                  below: [spot(left, 238, 36, words, 'below')],
                  add: spot(right, 250, 20, 100, 'below'),
              }
            : {
                  hub: spot(Math.round(w / 2), 164, 46, words + 40, 'above'),
                  above: [spot(left, 88, 32, words, 'below'), spot(right, 88, 32, words, 'below')],
                  below: [],
                  add: spot(left, 246, 20, 100, 'below'),
              };
    } else if (gather) {
        at = {
            hub: spot(248, 268, 54, 200, 'below'),
            above: [spot(98, 146, 44, 170, 'above'), spot(390, 146, 44, 170, 'above')],
            below: [spot(98, 400, 44, 170, 'below')],
            add: spot(380, 432, 20, 100, 'below'),
        };
    } else if (large) {
        at = {
            hub: spot(248, 268, 54, 180, 'below'),
            above: [spot(92, 142, 38, 156, 'above'), spot(247, 126, 38, 160, 'above'), spot(396, 142, 38, 148, 'above')],
            below: [spot(80, 268, 38, 150, 'below'), spot(116, 420, 38, 146, 'below'), spot(360, 420, 38, 146, 'below')],
            add: spot(248, 440, 20, 100, 'below'),
        };
    } else {
        at = {
            hub: spot(270, 268, 64, 190, 'below'),
            above: [spot(100, 158, 44, 170, 'above')],
            below: [spot(100, 392, 44, 170, 'below')],
            add: spot(394, 432, 24, 100, 'below'),
            spareAdd: spot(388, 92, 24, 100, 'below'),
        };
    }
    // What is out stands in a column on a wide picture, one under another with room for a name and two lines; the devices
    // that are away stand under it. Where the column is longer than the picture, the picture grows and its home goes to the
    // middle.
    const lower = !tall && away.length > 0;
    // Under «Подключения» there are two lines of names.
    const longer = yandex && connected.length > 0 ? 12 : 0;
    const gone = { x: 604, y: 456 };
    if (!tall) {
        const last = (lower ? 88 : 76) + COLUMN * (beyond - 1) + longer;
        if (lower && beyond > 3) gone.y = last + (yandex ? 112 : 120);
        h = Math.max(h, lower ? gone.y + 104 : last + 100);
        const down = Math.round((h - 568) / 2);
        const move = (one: Spot): Spot => ({ ...one, y: one.y + down });
        at = { hub: move(at.hub), above: at.above.map(move), below: at.below.map(move), add: move(at.add), ...(at.spareAdd ? { spareAdd: move(at.spareAdd) } : {}) };
    }
    const centre = add(hub.id, 'device', at.hub, { devices: [hub.id] });
    const seats = seat(guests, at.above, at.below);
    for (const [guest, place] of seats) {
        const alone = guest.devices.length === 1 ? guest.devices[0] : undefined;
        const circle = add(alone?.id ?? `all:${guest.kind}`, alone ? 'device' : 'group', place, { devices: guest.devices.map((device) => device.id), of: guest.kind });
        lines.push({ key: circle.key, from: centre.key, to: circle.key, who: circle.key, state: lineOf(guest.devices, input) });
    }

    // ── Beyond the wall ──
    let outer: Spot[];
    if (tall) {
        // Three to a row, so that a name has room; with many of them four, and three under them. The second row stands where
        // the lines from the hub pass between the circles of the first.
        const most = beyond > 5 ? 4 : 3;
        const rows = Math.ceil(beyond / most);
        const left = Math.round(w * 0.173);
        const middle = Math.round(w / 2);
        // How much room each name has before it meets the next one.
        const room = (x: number, count: number, row: number): number => (most === 4 ? (row && x === middle ? middle - 8 : Math.round(w / 4) + 2) : count === 3 ? middle - left - 4 : middle - 8);
        outer = Array.from({ length: rows }, (_, row) => {
            const count = Math.min(most, beyond - row * most);
            const eighths = (...of: number[]): number[] => of.map((part) => Math.round((w * part) / 8));
            const xs = most === 4 ? eighths(...(row === 0 ? [1, 3, 5, 7] : count === 1 ? [4] : count === 2 ? [1, 7] : [1, 4, 7])) : count === 3 ? [left, middle, w - left] : count === 2 ? [Math.round(w * 0.28), Math.round(w * 0.72)] : [Math.round(w * (row ? 0.67 : 0.5))];
            return xs.map((x) => spot(x, wall + (large ? 62 : 68) + row * ROW, 26, room(x, count, row), 'below'));
        }).flat();
        h = wall + (large ? 166 : 174) + Math.max(0, rows - 1) * ROW;
        if (beyond === 0) h = wall + 60;
    } else {
        const x = 592;
        const r = beyond > 4 || (lower && beyond > 3) ? 26 : beyond > 3 || large ? 28 : 32;
        // The two lines under «Подключения», when they are the last, end before the device below them.
        const last = yandex ? 334 : 318;
        const [from, to] = lower ? (beyond > 3 ? [88, 88 + COLUMN * (beyond - 1)] : [beyond === 1 ? 220 : 100, beyond === 1 ? 220 : last]) : beyond > 4 ? [76, 76 + COLUMN * (beyond - 1)] : beyond === 4 ? [94, 442] : beyond === 2 ? [164, 372] : [large ? 112 : 120, large ? 424 : 416];
        const full = lower ? beyond > 3 : beyond > 4;
        outer = spread(beyond, from, to).map((y, at) => spot(x, full && at === beyond - 1 ? y + longer : y, r, 176, 'below'));
    }
    // Among many the speaker's own way to Yandex passes nobody: it stands on the side of the speakers.
    const heard = circles.find((circle) => circle.of === 'station' || circle.devices.some((id) => speakers.some((device) => device.id === id)));
    const under = tall && yandex && beyond > 5 ? outer.splice(heard && heard.x > w / 2 ? 3 : 0, 1)[0] : undefined;
    const next = (): Spot => outer.shift() ?? spot(tall ? Math.round(w / 2) : 592, tall ? wall + 68 : 268, 26, 150, 'below');
    for (const { service, does } of services) {
        const circle = add(`service:${service.title}`, 'service', next(), { service, does });
        lines.push({ key: circle.key, from: centre.key, to: circle.key, who: circle.key, state: onlyInCalls(does) ? 'spare' : 'now', leaves: leavesFor(does) });
    }
    if (connected.length > 0) {
        add('connections', 'connections', next());
        lines.push({ key: 'connections', from: centre.key, to: 'connections', who: 'connections', state: 'now', leaves: ['requests'] });
    }
    if (yandex) {
        add('yandex', 'yandex', under ?? next());
        // One line from each circle of speakers; with several of them they show only when they are looked at.
        const ears = [...new Set(speakers.map((device) => circles.find((circle) => circle.devices.includes(device.id))).filter((circle): circle is Circle => !!circle))];
        for (const ear of ears)
            lines.push({
                key: `yandex:${ear.key}`,
                from: ear.key,
                to: 'yandex',
                who: 'yandex',
                state: yandexWorks ? 'now' : 'spare',
                leaves: leavesFor(yandexDoes),
                ...(ears.length > 1 && !yandexWorks ? { quiet: true } : {}),
            });
    }
    // The home's own way in from outside stands on the wall, and the devices that came by it are past it.
    const door = tall ? undefined : relay;
    if (door) {
        add(door.id, 'relay', spot(wall, gone.y - 28, 22, 104, 'below'), { devices: [door.id] });
        lines.push({ key: door.id, from: centre.key, to: door.id, who: door.id, state: awake(door) ? 'now' : 'waits' });
    }
    if (away.length > 0) {
        const alone = away.length === 1 ? away[0] : undefined;
        const kinds = new Set(away.map(kindOf));
        const circle = add(alone?.id ?? 'all:outside', alone ? 'device' : 'group', tall ? next() : spot(gone.x, gone.y, 36, 150, 'below'), {
            devices: away.map((device) => device.id),
            ...(kinds.size === 1 ? { of: [...kinds][0] } : {}),
            out: true,
        });
        const through = door && away.some(byRelay) ? door.id : centre.key;
        const does = (['hearing', 'model', 'voice'] as const).filter((work) => away.some((device) => input.doers[work].devices.includes(device.id)));
        // By the relay it leaves the home at the relay; straight, the line crosses the wall and says what goes.
        const leaves = through === centre.key && does.length > 0 ? { leaves: leavesFor(does) } : {};
        lines.push({ key: circle.key, from: through, to: circle.key, who: circle.key, state: lineOf(away, input), ...leaves });
    }

    // «Добавить» stands clear of the dots of the spare way.
    const spareBelow = !tall && !large && lines.some((line) => line.to === 'yandex' && at.below.some((place) => circles.some((circle) => circle.key === line.from && circle.y === place.y)));
    const plus = spareBelow && at.spareAdd ? at.spareAdd : at.add;
    return {
        tall,
        w,
        h,
        wall,
        hub: centre.key,
        circles,
        lines,
        rings: tall ? RINGS_TALL : RINGS,
        add: { x: plus.x, y: plus.y, r: plus.r },
        ...(door ? { gap: [gone.y - 58, gone.y + 40] as [number, number] } : {}),
    };
}

/** A service that comes in only when a call begins. */
export const onlyInCalls = (does: ServiceDoes[] | undefined): boolean => does?.length === 1 && does[0] === 'live';

/** How the line of a device, or of several of a kind, is: one that works makes it work. */
function lineOf(devices: HomeDevice[], input: SchemeInput): Line['state'] {
    const states = devices.map((device): Line['state'] => {
        if (sleeps(device)) return 'waits';
        if (!awake(device)) return 'spare';
        // A computer that gives the home nothing now comes in when it is needed.
        if (kindOf(device) === 'computer' && device.roles.includes('turbo') && !Object.values(input.doers).some((one) => one.devices.includes(device.id))) return 'spare';
        return 'now';
    });
    return states.includes('now') ? 'now' : states.includes('spare') ? 'spare' : 'waits';
}

// ─── What lights up ──────────────────────────────────────────────

export type Focus =
    | { at: 'all' }
    | { at: 'circle'; key: string }
    | { at: 'work'; work: SchemeWork }
    | { at: 'step'; step: number }
    | { at: 'sleep'; device: string };

/** What a press lights: the circles that take part (null: all of them), the lines things go along, and which way. */
export interface Lit {
    circles: string[] | null;
    /** 1 — from the line's first end to its second, -1 — back. */
    lines: Record<string, 1 | -1>;
    /** What is said on a line at home while it goes. */
    words: Record<string, Goes>;
    /** Lines drawn although they are quiet. */
    shown: string[];
    /** Circles with a lime ring besides the hub's. */
    ring: string[];
    /** Lines that wait, and the device that sleeps in the example. */
    waits: string[];
    asleep?: string;
}

const REST: Lit = { circles: null, lines: {}, words: {}, shown: [], ring: [], waits: [] };

/** The circles that hear for the home now: the speakers on the line, else the device the person sits at, else the hub. */
export function earsOf(scheme: Scheme, home: HomeDevices, mine?: string): string[] {
    const speakers = home.devices.filter((device) => device.kind === 'station' && awake(device));
    const found = (speakers.length ? speakers.map((device) => device.id) : [mine ?? scheme.hub]).map((id) => circleOf(scheme, id)?.key ?? scheme.hub);
    return [...new Set(found)];
}

/** A gathering of parts of one way: circles and lines once each. */
class Way {
    readonly circles = new Set<string>();
    readonly lines: Record<string, 1 | -1> = {};
    readonly words: Record<string, Goes> = {};
    readonly shown = new Set<string>();

    private readonly scheme: Scheme;

    constructor(scheme: Scheme) {
        this.scheme = scheme;
    }

    at(...keys: Array<string | undefined>): this {
        for (const key of keys) if (key) this.circles.add(key);
        return this;
    }

    /** From one circle to another by the line between them, whichever way it is kept, or by the relay; no line — the two alone. */
    go(from: string | undefined, to: string | undefined, word?: Goes): this {
        if (!from || !to) return this;
        this.at(from, to);
        if (from === to) return this;
        const between = (a: string, b: string): Line | undefined => this.scheme.lines.find((one) => (one.from === a && one.to === b) || (one.from === b && one.to === a));
        const line = between(from, to);
        if (!line) {
            const relay = this.scheme.circles.find((circle) => circle.kind === 'relay')?.key;
            return relay && between(from, relay) && between(relay, to) ? this.go(from, relay).go(relay, to, word) : this;
        }
        this.lines[line.key] = line.from === from ? 1 : -1;
        this.shown.add(line.key);
        if (word) this.words[line.key] = word;
        return this;
    }

    done(rest: Partial<Lit> = {}): Lit {
        return { circles: [...this.circles], lines: this.lines, words: this.words, shown: [...this.shown], ring: [...this.circles], waits: [], ...rest };
    }
}

/** The circle of a service, by its name. */
const serviceCircle = (scheme: Scheme, title: string | undefined): Circle | undefined => (title ? scheme.circles.find((circle) => circle.service && sameName(circle.service.title, title)) : undefined);

/** What a work goes through: from the ears by the hub to who does it, or back. */
function wayOf(way: Way, scheme: Scheme, by: Doer, work: Exclude<SchemeWork, 'talk'>, ears: string[]): Way {
    const hub = scheme.hub;
    // The speaker's own way: what Yandex hears and says goes past the hub.
    if (by.yandex) for (const ear of ears) way.go(ear, 'yandex');
    const devices = by.devices.map((id) => circleOf(scheme, id)?.key);
    const services = by.services.map((service) => serviceCircle(scheme, service.title)?.key);
    if (by.yandex && devices.length + services.length === 0) return way;
    if (work === 'hearing') for (const ear of ears) way.go(ear, hub);
    if (work === 'voice') for (const ear of ears) way.go(hub, ear);
    way.at(hub);
    for (const service of services) way.go(hub, service);
    // The voice a device makes comes back to the hub.
    for (const device of devices)
        if (work === 'voice') way.go(device, hub, 'voice');
        else way.go(hub, device, work === 'hearing' ? 'sound' : work === 'works' ? 'tasks' : 'text');
    // One speaker that hears and a hub that does the work itself: what goes between them is said on their line.
    if ((work === 'hearing' || work === 'voice') && devices[0] === hub && ears.length === 1 && ears[0] !== hub) {
        const line = scheme.lines.find((one) => one.from === hub && one.to === ears[0]);
        if (line) way.words[line.key] = work === 'hearing' ? 'sound' : 'voice';
    }
    return way;
}

export interface LitInput {
    home: HomeDevices;
    doers: Doers;
    /** The services that hear and speak, with their models (`doerOfStep`). */
    known?: ServiceIn[];
    mine?: string;
    steps?: PhraseStep[];
    /** Who takes over the works of the device that sleeps in the example. */
    falls?: Fall[];
}

/** What lights up for a press on the picture or beside it. */
export function litOf(scheme: Scheme, focus: Focus, input: LitInput): Lit {
    const way = new Way(scheme);
    const ears = earsOf(scheme, input.home, input.mine);
    const hub = scheme.hub;
    switch (focus.at) {
        case 'all':
            return REST;
        case 'circle': {
            const circle = scheme.circles.find((one) => one.key === focus.key);
            if (!circle) return REST;
            if (circle.key === hub) {
                for (const line of scheme.lines) if (line.from === hub && line.state === 'now') way.go(hub, line.to);
                // What came by the relay is linked with the hub too.
                for (const line of scheme.lines) if (line.from !== hub && line.to !== 'yandex' && way.circles.has(line.from)) way.go(line.from, line.to);
                return way.at(hub).done({ ring: [] });
            }
            return beside(way, scheme, circle).done({ ring: [] });
        }
        case 'work': {
            if (focus.work !== 'talk') return wayOf(way, scheme, input.doers[focus.work], focus.work, ears).done();
            for (const ear of ears) way.go(hub, ear);
            return way.at(hub).done();
        }
        case 'step': {
            const step = input.steps?.[focus.step];
            if (!step) return REST;
            const ear = circleOf(scheme, step.ear)?.key ?? ears[0] ?? hub;
            if (step.kind === 'heard' || step.kind === 'said') return way.at(ear).done();
            if (step.kind === 'tool') {
                const place = step.outside ? 'connections' : undefined;
                return (place && scheme.circles.some((circle) => circle.key === place) ? way.go(hub, place) : way.at(hub)).done();
            }
            return wayOf(way, scheme, doerOfStep(step, input.doers, input.home, input.known), WORK_OF[step.kind], [ear]).done();
        }
        case 'sleep':
            return litAsleep(scheme, focus.device, input, way, ears);
    }
}

/** A circle and what it is linked with. Things go from the one who sends: a speaker and a phone to the hub, the hub to the rest. */
function beside(way: Way, scheme: Scheme, circle: Circle): Way {
    const hub = scheme.hub;
    way.at(circle.key);
    for (const line of scheme.lines) {
        if (line.from !== circle.key && line.to !== circle.key) continue;
        const other = line.from === circle.key ? line.to : line.from;
        way.at(other);
        way.shown.add(line.key);
        if (line.state !== 'now') continue;
        const sends = circle.of === 'station' || circle.of === 'phone' || circle.kind === 'relay';
        if (circle.kind === 'relay') way.go(line.to, line.from);
        // What is outside is linked with the hub by the relay: the whole way lights up.
        else if (scheme.circles.some((one) => one.key === other && one.kind === 'relay')) way.go(...(sends ? [circle.key, hub] : [hub, circle.key]) as [string, string]);
        else way.lines[line.key] = line.to === 'yandex' || !sends || line.to !== circle.key ? 1 : -1;
    }
    return way;
}

/** «Что будет, если Мак уснёт»: who goes on, whom the works go to, and which lines wait. */
function litAsleep(scheme: Scheme, device: string, input: LitInput, way: Way, ears: string[]): Lit {
    const asleep = circleOf(scheme, device)?.key ?? device;
    const hub = scheme.hub;
    const spare = scheme.circles.some((circle) => circle.key === 'yandex');
    if (asleep === hub) {
        // Without the hub nothing answers but the speakers: by Alice, or by themselves where they keep a copy of the home.
        const alone = ears.filter((ear) => ear !== hub);
        way.at(...alone);
        const alice = alone.filter((ear) => scheme.circles.find((circle) => circle.key === ear)?.devices.some((id) => !input.home.devices.find((one) => one.id === id)?.copy));
        if (spare) for (const ear of alice) way.go(ear, 'yandex');
        return way.done({
            asleep,
            ring: spare && alice.length > 0 ? ['yandex'] : [],
            waits: scheme.lines.filter((line) => line.to !== 'yandex').map((line) => line.key),
        });
    }
    const ring: string[] = [];
    // Everything that does not need the sleeping one goes on.
    way.at(hub);
    for (const line of scheme.lines) if (line.state === 'now' && line.to !== asleep && line.from !== asleep) way.at(line.from, line.to);
    for (const fall of input.falls ?? []) {
        if (fall.by === 'yandex' || fall.by === 'alice') {
            if (!spare) continue;
            for (const ear of ears) way.go(ear, 'yandex');
            ring.push('yandex');
            continue;
        }
        const next = fall.by === 'device' ? circleOf(scheme, fall.device)?.key : serviceCircle(scheme, fall.title)?.key;
        if (!next) continue;
        way.go(hub, next);
        if (next !== hub) ring.push(next);
    }
    return way.done({ asleep, ring: [...new Set(ring)], waits: scheme.lines.filter((line) => line.to === asleep || line.from === asleep).map((line) => line.key) });
}

// ─── The way of a phrase ─────────────────────────────────────────

/** A step of a phrase as people read it: heard, recognized, thought, looked up, voiced, said. */
export interface PhraseStep {
    kind: 'heard' | 'recognize' | 'think' | 'tool' | 'voice' | 'said';
    ms?: number;
    by?: RequestStep['by'];
    what?: string;
    /** `what` is an app of the home, not a skill of the hub's own. */
    app?: boolean;
    /** The device of the home that did it, by the hub's word; none — the hub itself, or an older hub that does not say. */
    device?: string;
    /** A look-up the hub knows to have gone outside. Of an app's own it does not know. */
    outside?: boolean;
    /** The device the phrase was said to. */
    ear?: string;
}

/** The hub itself among the doers of a step (the gateway's `helpers/now.rs`, `HUB`). */
const HUB = 'hub';

/** The tag of a computer's own microphone and keyboard, whichever computer it is (gateway: channel/mod.rs, `DEVICE`). */
const COMPUTER = 'computer';

/**
 * The device a phrase was said to, by the tag its request names: a speaker's, a phone's, a computer's own microphone. The
 * hub does not say which computer: its own when the hub is one, else the one the panel is open on, else the only one.
 */
export function earOfRequest(request: RequestView, home: HomeDevices, mine?: string): string | undefined {
    const tag = request.device;
    const speaker = home.devices.find((device) => device.kind === 'station' && device.device === tag);
    if (speaker) return speaker.id;
    if (tag.startsWith('phone:')) return home.devices.find((device) => device.id === `turbo:${tag.slice('phone:'.length)}`)?.id;
    if (tag !== COMPUTER) return undefined;
    const computers = home.devices.filter((device) => device.kind === 'computer' && !device.relay);
    const here = computers.find((device) => device.id === home.centre) ?? computers.find((device) => device.id === mine) ?? (computers.length === 1 ? computers[0] : undefined);
    return here?.id ?? home.centre;
}

/** Whether the scheme has a way to show for a request: an answer to words said or typed, not a message read out. */
export const hasWay = (request: RequestView | undefined): request is RequestView =>
    !!request && request.kind !== 'say' && request.status !== 'active' && request.steps.some((step) => step.phase === 'think' || step.phase === 'tool');

/** The hub's own rule in place of a name for people: «talk:read». */
const isRule = (what: string | undefined): boolean => !!what?.startsWith('talk:');

/**
 * The steps of a phrase, in order, each once: what was heard, the recognition, the thinking, what was looked up, the voice,
 * the answer. The thinking goes on between look-ups, so its parts are one step; so are several calls of one tool. A phrase
 * that an app or a skill of the hub took by itself was not thought about by any model.
 */
export function stepsOf(request: RequestView, home: HomeDevices, mine?: string): PhraseStep[] {
    const ear = earOfRequest(request, home, mine);
    const of = (phase: RequestStep['phase']): RequestStep[] => request.steps.filter((step) => step.phase === phase);
    const total = (steps: RequestStep[]): number | undefined => (steps.some((step) => step.ms !== undefined) ? steps.reduce((sum, step) => sum + (step.ms ?? 0), 0) : undefined);
    const one = (kind: PhraseStep['kind'], steps: RequestStep[], rest: Partial<PhraseStep> = {}): PhraseStep => {
        const last = steps.at(-1);
        return { kind, ms: total(steps), by: last?.by, what: last?.what, device: last?.device, ear, ...rest };
    };
    const steps: PhraseStep[] = [];
    const spoken = request.kind === 'voice';
    const recognized = of('recognize');
    const listened = of('listen');
    steps.push({ kind: 'heard', ear, by: listened[0]?.by });
    if (recognized.length) steps.push(one('recognize', recognized));
    else if (listened.some((step) => step.by === 'yandex' || step.by === 'cloud')) steps.push(one('recognize', listened, { ms: undefined }));
    const own = (step: RequestStep): boolean => !!step.app || (request.executor === 'own' && step.by === 'own' && !step.device);
    const thought = of('think').filter((step) => !own(step));
    if (thought.length) steps.push(one('think', thought));
    const took = of('think').filter(own);
    // By a rule that has no name for people: the hub itself understood it.
    const ruled = took.filter((step) => !step.app && (!step.what || isRule(step.what)));
    if (ruled.length) steps.push(one('think', ruled, { device: HUB }));
    const tools = new Map<string, RequestStep[]>();
    for (const step of [...took.filter((step) => !ruled.includes(step)), ...of('tool').filter((step) => !isRule(step.what))]) tools.set(step.what ?? step.app ?? '', [...(tools.get(step.what ?? step.app ?? '') ?? []), step]);
    for (const calls of tools.values()) steps.push(one('tool', calls, { app: calls.some((step) => !!step.app), outside: calls.some((step) => step.by === 'cloud' || step.by === 'yandex') }));
    const voiced = of('speak');
    if (voiced.length) steps.push(one('voice', voiced));
    if (request.answer?.trim() || voiced.length) steps.push({ kind: 'said', ear, by: spoken ? voiced.at(-1)?.by : undefined });
    return steps;
}

/** The work a step of a phrase is of. */
const WORK_OF = { recognize: 'hearing', think: 'model', voice: 'voice' } as const;

/**
 * Who did a step: by the step's own word, else who does that work now. `known`: the services that hear and speak, with
 * their models. In a call another one may do it than the one chosen for a phrase, and its model tells which.
 */
export function doerOfStep(step: PhraseStep, doers: Doers, home: HomeDevices, known: ServiceIn[] = []): Doer {
    if (step.kind !== 'recognize' && step.kind !== 'think' && step.kind !== 'voice') return doer({});
    if (step.by === 'yandex') return doer({ yandex: true });
    const now = doers[WORK_OF[step.kind]];
    if (step.by === 'cloud') {
        const model = step.what;
        const has = (service: ServiceIn): boolean => !!model && !!service.models?.includes(model);
        const own = now.services.filter(has);
        const named = own.length || step.kind === 'think' ? own : known.filter(has).slice(0, 1);
        const services = named.length ? named : now.services;
        return doer({ services: services.length ? services : [{ title: model ?? '' }] });
    }
    const id = step.device === HUB ? home.centre : step.device;
    if (id && home.devices.some((device) => device.id === id)) return doer({ devices: [id] });
    return now;
}

// ─── Lines and words on them ─────────────────────────────────────

type End = Pick<Circle, 'x' | 'y' | 'r'> & { words?: Circle['words'] };

/** The name and a line under a circle: a line that goes straight down begins after them. */
const UNDER = 46;

export interface Stretch {
    x1: number;
    y1: number;
    x2: number;
    y2: number;
}

/** Where a line leaves one circle and stops before the other, six pixels off each. */
export function endsOf(from: End, to: End, gap = 6): Stretch {
    const length = Math.hypot(to.x - from.x, to.y - from.y) || 1;
    const ux = (to.x - from.x) / length;
    const uy = (to.y - from.y) / length;
    const round = (value: number): number => Math.round(value * 10) / 10;
    const off = from.r + gap + (from.words === 'below' && uy > 0.92 ? UNDER : 0);
    return { x1: round(from.x + ux * off), y1: round(from.y + uy * off), x2: round(to.x - ux * (to.r + gap)), y2: round(to.y - uy * (to.r + gap)) };
}

/** How wide the words are in the language of the screen. */
export interface Widths {
    /** A circle's name, and what stands under it: the widest of its lines and how many there are. */
    words: (circle: Circle) => { name: number; said: number; lines: number };
    /** What leaves the home, as it is said on the wall. */
    leaves: (leaves: Leaves[]) => number;
    /** The plus's «Добавить»; 0: there is no plus. */
    add: number;
}

/** The words at a circle: half of their width, and how far from its middle they end. */
function wordsBy(circle: Circle, widths: Widths): { half: number; end: number } {
    const { name, said, lines } = widths.words(circle);
    return { half: Math.min(Math.max(name, said), circle.w) / 2, end: circle.r + 28 + lines * 16 };
}

/** A line as it is drawn. On a phone the one that goes to the second row beyond the wall leaves out the names it passes under. */
export function stretchesOf(scheme: Scheme, line: Line, widths: Widths): Stretch[] {
    const [from, to] = [line.from, line.to].map((key) => scheme.circles.find((circle) => circle.key === key));
    if (!from || !to) return [];
    const whole = endsOf(from, to);
    if (!scheme.tall) return [whole];
    const [dx, dy] = [whole.x2 - whole.x1, whole.y2 - whole.y1];
    /** The part of the line, in shares of it, between two values of one axis. */
    const between = (start: number, step: number, low: number, high: number): [number, number] => {
        if (!step) return start > low && start < high ? [0, 1] : [1, 0];
        const [one, two] = [(low - start) / step, (high - start) / step];
        return one < two ? [one, two] : [two, one];
    };
    const names = scheme.circles
        .filter((circle) => circle !== from && circle !== to && circle.y > scheme.wall)
        .map((circle): [number, number] => {
            const { half, end } = wordsBy(circle, widths);
            const [across, down] = [between(whole.x1, dx, circle.x - half - 3, circle.x + half + 3), between(whole.y1, dy, circle.y + circle.r + 3, circle.y + end)];
            return [Math.max(across[0], down[0], 0), Math.min(across[1], down[1], 1)];
        })
        .filter(([start, end]) => end > start)
        .sort((a, b) => a[0] - b[0]);
    const round = (value: number): number => Math.round(value * 10) / 10;
    const out: Stretch[] = [];
    let at = 0;
    for (const [start, end] of [...names, [1, 1]]) {
        if (start > at) out.push({ x1: round(whole.x1 + dx * at), y1: round(whole.y1 + dy * at), x2: round(whole.x1 + dx * start), y2: round(whole.y1 + dy * start) });
        at = Math.max(at, end);
    }
    return out;
}

export interface Pill {
    line: string;
    x: number;
    y: number;
}

/** Where a circle's words begin: under it, or over it. */
const wordsAt = ({ y, r, words }: Circle): number => (words === 'below' ? y + r : y - r);

/** The name and the line under it, from their first line to the last. */
const WORDS = 40;

/** Whether the names of `circles` have room as they are: none is cut, none touches another circle's words or the plus's. */
export function namesFit(scheme: Scheme, circles: Circle[], widths: Widths): boolean {
    const beside = (x: number, half: number, y: number, circle: Circle, own: number): boolean => Math.abs(y - wordsAt(circle)) < WORDS && Math.abs(x - circle.x) < half + own + 2;
    return circles.every((circle) => {
        const { name } = widths.words(circle);
        const others = scheme.circles.filter((other) => other !== circle);
        const touches = others.some((other) => {
            const { name: its, said } = widths.words(other);
            return beside(other.x, Math.min(Math.max(its, said), other.w) / 2, wordsAt(other), circle, name / 2);
        });
        return name <= circle.w && !touches && !beside(scheme.add.x, widths.add / 2, scheme.add.y + scheme.add.r, circle, name / 2);
    });
}

/** Steps along a line, in pixels, with which its words still lie on the wall. */
const ON_WALL = [0, 6, -6, 12, -12, 18, -18, 24, -24, 30, -30, 36, -36];

/** Steps along a line away from the wall, in its lengths, for words whose place on the wall is taken: towards the home first. */
const ASIDE = [-0.12, 0.12, -0.17, 0.17, -0.22, 0.22, -0.24, -0.28, 0.28, -0.36];

/**
 * Where the words about what leaves the home stand: on the wall, where the line crosses it, a little along it if a circle
 * or a name is in the way. With no place there they go along their line to the nearest free one. What is spare comes last,
 * for it says nothing most of the time.
 */
export function pillsOf(scheme: Scheme, widths: Widths): Pill[] {
    const at = new Map(scheme.circles.map((circle) => [circle.key, circle]));
    const placed: Array<Pill & { half: number }> = [];
    const near = (x: number, y: number, half: number): boolean => placed.some((pill) => Math.abs(pill.x - x) < half + pill.half + 4 && Math.abs(pill.y - y) < 27);
    // Neither a circle nor its name and what stands under it is covered.
    const named = scheme.circles.map((circle) => ({ circle, ...wordsBy(circle, widths) }));
    const over = (x: number, y: number, half: number): 'nothing' | 'corner' | 'much' => {
        let covers: 'nothing' | 'corner' = 'nothing';
        for (const { circle, half: its, end } of named) {
            const [dx, dy] = [Math.abs(circle.x - x), y - circle.y];
            const away = circle.words === 'below' ? dy : -dy;
            const inside = circle.r + 2 - Math.hypot(Math.max(dx - half, 0), Math.max(Math.abs(dy) - 13, 0));
            if (inside > 12 || (away + 13 > circle.r + 6 && away - 13 < end && dx < half + its + 2)) return 'much';
            if (inside > 0) covers = 'corner';
        }
        return covers;
    };
    for (const line of [...scheme.lines.filter((one) => one.leaves?.length), ...scheme.lines.filter((one) => one.leaves?.length === 0)]) {
        const from = at.get(line.from);
        const to = at.get(line.to);
        if (!from || !to || !line.leaves) continue;
        const half = widths.leaves(line.leaves) / 2;
        const run = (scheme.tall ? to.y - from.y : to.x - from.x) || 1;
        const across = (scheme.wall - (scheme.tall ? from.y : from.x)) / run;
        const along = (share: number): { x: number; y: number } => ({ x: Math.round(from.x + (to.x - from.x) * share), y: Math.round(from.y + (to.y - from.y) * share) });
        const free = (steps: number[]): Array<{ x: number; y: number }> => steps.map((step) => along(across + step)).filter((one) => !near(one.x, one.y, half));
        const onWall = free(ON_WALL.filter((step) => Math.abs(step) <= (scheme.tall ? 6 : half - 10)).map((step) => step / run));
        const aside = free(ASIDE);
        const where = (places: typeof aside, covers: ReturnType<typeof over>) => places.find((one) => over(one.x, one.y, half) === covers);
        const said = line.leaves.length > 0;
        // What does leave is said beside the wall even over a corner of a circle, and over words only when there is no other
        // place on its line, or not at all, and then the card says it; that nothing does, only where there is room.
        const place = where(onWall, 'nothing') ?? (said ? where(onWall, 'corner') : undefined) ?? where(aside, 'nothing') ?? (said ? (where(aside, 'corner') ?? onWall[0]) : undefined);
        if (place) placed.push({ line: line.key, ...place, half });
    }
    return placed.map(({ line, x, y }) => ({ line, x, y }));
}

// ─── Who does what, from the hub's own words ─────────────────────

/** A row of «Где сейчас» as the scheme's doer: the hub's own computer is the hub. */
export function doerOfRow(row: WhereRow | undefined, view: HelpersView | null | undefined, home: HomeDevices): Doer {
    if (!row || row.by === 'none') return doer({});
    if (row.by === 'here') return doer({ devices: [home.centre] });
    if (row.by === 'yandex') return doer({ yandex: true });
    if (row.by === 'cloud') return doer({ services: [{ title: row.name ?? '' }] });
    const helper = view?.helpers.find((entry) => entry.id === row.helper);
    if (helper?.builtin) return doer({ devices: [home.centre] });
    // DuoWave's own cloud among the helpers is a service, not a device of the home.
    if (helper?.kind === 'cloud') return doer({ services: [{ title: helper.name }] });
    return doer({ devices: [`turbo:${row.helper}`] });
}

/** The same with the services' marks: the hub's row gives a service its name alone. */
export const marked = (by: Doer, known: ServiceIn[]): Doer => ({ ...by, services: by.services.map((service) => ({ brand: known.find((one) => sameName(one.title, service.title))?.brand, ...service })) });

/**
 * Who thinks. The hub's row says who answers now; the fast and the smart model may be of two services, or one of them of a
 * device at home, and what goes to a cloud is on the picture all the same. A model that answers in place of the chosen ones
 * stands alone.
 */
export function thinkerOf(row: WhereRow | undefined, brain: Pick<BrainView, 'choice' | 'providers' | 'env'> | null | undefined, view: HelpersView | null | undefined, home: HomeDevices): Doer {
    const now = doerOfRow(row, view, home);
    if (!brain) return now;
    const { choice, providers, env } = brain;
    const clouds: ServiceIn[] = [];
    const devices: string[] = [];
    for (const pick of [choice.fast, choice.smart]) {
        const provider = pick && providers.find((entry) => entry.id === pick.provider);
        if (!pick || !provider) continue;
        if (!provider.cloud) {
            const id = provider.helper && !provider.helper.builtin ? `turbo:${provider.helper.id}` : home.centre;
            if (!devices.includes(id)) devices.push(id);
            continue;
        }
        const same = clouds.find((entry) => sameName(entry.title, provider.title));
        if (same) same.models?.push(pick.model);
        else clouds.push({ title: provider.title, brand: provider.brand, models: [pick.model] });
    }
    if (!choice.fast && env.usable && env.cloud) clouds.push({ title: env.title, models: [env.models.fast, env.models.smart] });
    if (!row) return doer({ devices, services: clouds });
    if (now.yandex) return now;
    if (now.services.length) {
        if (clouds.some((entry) => sameName(entry.title, now.services[0].title))) return doer({ devices, services: clouds });
        const provider = providers.find((entry) => sameName(entry.title, now.services[0].title));
        return doer({ services: [{ ...now.services[0], brand: provider?.brand }] });
    }
    return now.devices.length ? doer({ devices: now.devices, services: clouds }) : now;
}

/** Who takes over a work while a device sleeps: another device, a cloud, Yandex, Alice, nobody; the works wait for it. */
export interface Fall {
    work: Exclude<SchemeWork, 'talk'>;
    by: 'device' | 'cloud' | 'backup' | 'yandex' | 'alice' | 'text' | 'waits' | 'none';
    /** The device that takes it. */
    device?: string;
    /** The backup model's service; `outside` — it is a cloud: the text leaves the home then. */
    title?: string;
    outside?: boolean;
}

export interface FallsInput extends FallInput {
    view: HelpersView;
    home: HomeDevices;
    doers: Doers;
    /** «Запасная», where it stands (screens/brain-backup.ts, `backupPlace`). */
    backup?: { title: string; cloud: boolean; helper?: string } | null;
}

/**
 * Who takes over what a computer does now, once it sleeps, as the hub goes down its list (gateway: helpers/now.rs): the
 * hub's own computer, the next Турбо that gives the same, the backup model, then what `fallOf` says of the hearing and the
 * voice. Only the works it does now.
 */
export function fallsOf(device: string, input: FallsInput): Fall[] {
    const { view, home, doers } = input;
    const gives = (entry: HelpersView['helpers'][number], work: Fall['work']): boolean =>
        entry.enabled && entry.allowed !== false && !entry.without.includes(work) && (!!entry.builtin || entry.state === 'up') && entry.abilities.some((one) => one.id === work && one.ready);
    const next = (work: Fall['work']): string | undefined => {
        const order = [...view.helpers.filter((entry) => entry.builtin), ...view.helpers.filter((entry) => !entry.builtin)];
        const found = order.find((entry) => (entry.builtin ? home.centre : `turbo:${entry.id}`) !== device && gives(entry, work));
        return found && (found.builtin ? home.centre : `turbo:${found.id}`);
    };
    const falls: Fall[] = [];
    for (const work of ['hearing', 'voice', 'works', 'model'] as const) {
        if (!doers[work].devices.includes(device)) continue;
        const { backup } = input;
        if (work === 'model' && backup && (!backup.helper || `turbo:${backup.helper}` !== device) && !(backup.cloud && input.away !== 'any')) {
            falls.push({ work, by: 'backup', title: backup.title, outside: backup.cloud });
            continue;
        }
        const other = next(work);
        if (other) falls.push({ work, by: 'device', device: other });
        else if (work === 'works') falls.push({ work, by: 'waits' });
        else if (work === 'model') falls.push({ work, by: input.station && input.mode !== 'own' ? 'alice' : 'none' });
        else falls.push({ work, by: fallOf(work, input).by });
    }
    return falls;
}

/**
 * Whether Yandex may answer some day: a speaker without a copy of the home is the usual Alice while its hub is away, and a
 * hub on a speaker gives her what no other one can do.
 */
export function yandexSpare(home: HomeDevices, input: FallInput): boolean {
    const speakers = home.devices.filter((device) => device.kind === 'station');
    if (speakers.some((device) => device.id !== home.centre && !device.copy)) return true;
    return speakers.some((device) => device.id === home.centre) && (['hearing', 'voice'] as const).some((work) => fallOf(work, input).by === 'yandex');
}

/** The scheme comes first on «Дом»; what the person chose is remembered on this device. */
export type SchemeView = 'scheme' | 'list';

export const viewOf = (kept: string | null | undefined): SchemeView => (kept === 'list' ? 'list' : 'scheme');

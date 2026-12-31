// What the home knows of new versions, one for the whole panel: the dots, the strip over a place, «Обновления» and the
// devices' pages say the same (docs/plans/hub-and-devices.md, stage 6). The hub gathers it. From a hub of a release
// before this list, and while the hub is away, it is put together here (home-updates.ts, `pieced`).

import { useEffect, useMemo, useState } from 'preact/hooks';

import { ApiError, HubAway, api, can, ownApi, problemOf } from './api';
import type { HomeDevice, HomeUpdateDevice, HomeUpdates, UpdateStatus } from './api';
import { ownOs } from './device-word';
import { centreOf, useHome } from './home-devices';
import { type NamedDevice, type Pieces, goes, offersOf, pieced, whileAway } from './home-updates';
import { tr } from './i18n';
import { stationUpdatePressable, stationUpdateStep } from './station-update';
import { VIA, VIA_LINK } from './via';

/** «Обновления» asks the releases by itself when they were read longer ago than this. */
const FRESH_MS = 10 * 60_000;
/** While an update goes; the page while nothing does; the rest of the panel. A window through the pass hears its hub's
 * news only, so what this computer found is read for more often. */
const GOING_MS = 2500;
const PAGE_MS = 30_000;
const READ_MS = VIA ? 5 * 60_000 : 60 * 60_000;
/** A device that puts a new version in is back within this. */
const RESTARTS_MS = 10 * 60_000;

interface Known {
    view?: HomeUpdates;
    pieces?: Pieces;
    /** The gateway asked did not answer since: it starts again with its new version. */
    away?: boolean;
}

let known: Known | null = null;
let problem: string | null = null;
let answeredAt = 0;
let reading: Promise<void> | null = null;
const listeners = new Set<() => void>();

function tell(next: Known | null): void {
    known = next;
    listeners.forEach((listener) => listener());
}

function take(next: Known | null): void {
    answeredAt = Date.now();
    tell(next);
}

function going({ view, pieces }: Known): boolean {
    if (view) return goes(view);
    const { hub, own, station } = pieces ?? {};
    return !!((hub?.installing && !hub.trial) || own?.installing || station?.live.updating || station?.afterComputer);
}

async function read(): Promise<void> {
    const pieces = async (hub: boolean): Promise<Pieces> => {
        const [status, own, station] = await Promise.all([
            hub ? api.updates().catch(() => null) : null,
            api.ownUpdates().catch(() => null),
            VIA && !VIA_LINK ? api.stationFromComputer(VIA).then((view) => view.station ?? null).catch(() => null) : null,
        ]);
        return { hub: status, own, station };
    };
    try {
        take({ view: await api.homeUpdates() });
    } catch (e) {
        if (e instanceof ApiError && e.status === 404) take(VIA ? { pieces: await pieces(true) } : null);
        else if (known && going(known) && Date.now() - answeredAt < RESTARTS_MS) tell({ ...known, away: true });
        else if (e instanceof HubAway) take({ pieces: await pieces(false) });
    }
}

/** What is known now, without a look into the releases. */
export function readHomeUpdates(): Promise<void> {
    reading ??= read().finally(() => {
        reading = null;
    });
    return reading;
}

function useKnown(): Known | null {
    const [, rerender] = useState(0);
    useEffect(() => {
        const update = (): void => rerender((n) => n + 1);
        listeners.add(update);
        update();
        return () => void listeners.delete(update);
    }, []);
    return known;
}

const named = (device: HomeDevice | undefined): NamedDevice | undefined =>
    device && { id: device.id, kind: device.kind === 'station' ? 'speaker' : 'computer', name: device.name, os: device.os };

/** The list of «Обновления»; null while it is not read. */
export function useHomeUpdates(): HomeUpdates | null {
    const now = useKnown();
    const { view: home, mine } = useHome();
    return useMemo(() => {
        const view =
            now?.view ??
            (now?.pieces &&
                pieced(now.pieces, {
                    hub: named(centreOf(home)) ?? { id: 'hub', kind: VIA_LINK ? 'computer' : 'speaker', name: '' },
                    own: named(mine) ?? { id: 'this', kind: 'computer', name: tr.one.thisComputer, os: ownOs() },
                }));
        return (now?.away && view ? whileAway(view) : view) ?? null;
    }, [now, home, mine]);
}

/** Reads the list for the whole panel (app.tsx) while someone who may update is signed in. */
export function useUpdatesReader(on: boolean): void {
    const now = useKnown();
    const every = now && going(now) ? GOING_MS : READ_MS;
    useEffect(() => {
        if (!on) return;
        void readHomeUpdates();
        const timer = window.setInterval(() => void readHomeUpdates(), every);
        return () => window.clearInterval(timer);
    }, [on, every]);
}

/** «Обновления» is open: the list is kept fresh, and the releases are looked at when that was long ago. */
export function useUpdatesPage(): { view: HomeUpdates | null; checking: boolean; problem: string | null } {
    const now = useKnown();
    const view = useHomeUpdates();
    const [checking, setChecking] = useState(false);
    // While it goes, the panel's own reader asks often enough; for one who may not update there is none.
    const every = !now || !going(now) ? PAGE_MS : can('system.update') ? null : GOING_MS;
    useEffect(() => {
        if (every === null) return;
        const timer = window.setInterval(() => void readHomeUpdates(), every);
        return () => window.clearInterval(timer);
    }, [every]);
    useEffect(() => {
        let alive = true;
        const open = async (): Promise<void> => {
            await readHomeUpdates();
            if (!alive || !known || going(known) || !can('system.update')) return;
            const { hub, own } = known.pieces ?? {};
            const read = known.view ? [known.view] : [hub, own].filter((status): status is UpdateStatus => !!status);
            if (!read.some(({ feed, checkedAt }) => feed && (!checkedAt || Date.now() - Date.parse(checkedAt) > FRESH_MS))) return;
            setChecking(true);
            await checkHomeUpdates().catch(() => undefined);
            if (alive) setChecking(false);
        };
        void open();
        return () => {
            alive = false;
        };
    }, []);
    return { view, checking, problem };
}

/** A button of the page or of the strip: what went wrong stands on the page until the next press. */
export async function pressed(job: () => Promise<void>): Promise<void> {
    problem = null;
    try {
        await job();
    } catch (e) {
        problem = problemOf(e);
    }
    tell(known);
}

/** «Проверить сейчас»: the releases are read anew everywhere. */
export async function checkHomeUpdates(): Promise<void> {
    if (!known?.pieces) return take({ view: await api.checkHomeUpdates() });
    await Promise.allSettled([api.checkUpdates(), api.ownCheckUpdates()]);
    await readHomeUpdates();
}

/** «Обновить всё». `alone`: the speaker from the releases, without its computer. */
export async function updateHome(alone = false): Promise<void> {
    if (!known?.pieces) return take({ view: await api.installHomeUpdates(alone) });
    // An older hub: the two buttons there were. This computer gives its speaker the new version, after itself if need be.
    const { hub, own, station } = known.pieces;
    const offer = hub?.available?.version;
    if (alone) await api.installUpdateAlone();
    else if (VIA && station && stationUpdatePressable(stationUpdateStep(station, offer))) await api.updateStationFromComputer(VIA, offer);
    else {
        if (hub?.available && (hub.canInstall || hub.canInstallAlone)) await (hub.canInstall ? api.installUpdate() : api.installUpdateAlone());
        if (own?.available && own.canInstall) await api.ownInstallUpdate();
    }
    await readHomeUpdates();
}

export async function callOffUpdates(): Promise<void> {
    take({ view: await api.callOffHomeUpdates() });
}

/** «Обновлять колонку автоматически»: the computer that updates it keeps the switch. */
export async function setSpeakerAuto(on: boolean): Promise<void> {
    if (!known?.pieces) return take({ view: await api.setSpeakerAutoUpdate(on) });
    await ownApi.setStationAutoUpdate(on, VIA ?? undefined);
    await readHomeUpdates();
}

/** The version a gateway offers itself, when it does not go in already. */
export function offeredVersion(status: UpdateStatus | null): string | null {
    if (!status?.available || status.installing || !can('system.update')) return null;
    return status.available.version;
}

/** There is something newer at home: for the dots. */
export function useOfferedVersion(): string | null {
    const view = useHomeUpdates();
    return can('system.update') ? offersOf(view) : null;
}

/** The newer version a row has on offer. */
export const offerOf = (row: HomeUpdateDevice | undefined): string | null => (can('system.update') && row && row.state !== 'done' && row.to) || null;

/** What the hub itself is offered: never this computer's version in a speaker's window. */
export function useHubOffered(): string | null {
    return offerOf(useHomeUpdates()?.devices.find((row) => row.hub));
}

/** What this computer is offered: its own row, or the hub's where the panel is the computer's own. */
export function useOwnOffered(): string | null {
    const rows = useHomeUpdates()?.devices;
    const { mine } = useHome();
    return offerOf(rows?.find((row) => row.id === mine?.id) ?? (VIA ? undefined : rows?.find((row) => row.hub)));
}

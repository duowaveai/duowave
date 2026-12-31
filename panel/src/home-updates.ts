// «Обновления» without DOM (docs/plans/hub-and-devices.md, stage 6): which card the page shows, what is said of each
// device, and the list put together here when the hub is older than its own one or is away. The words are the page's
// (screens/set/updates.tsx); panel-check takes this file as it is.

import type { HomeUpdateDevice, HomeUpdates, StationGatewayView, UpdateStatus } from './api';
import { stationUpdateStep } from './station-update.ts';
import { notOlder } from './update-offer.ts';

/**
 * The card on top. `asleep`: nothing can go before a computer wakes up. `hand`: what is newer goes in only where it runs.
 * `unread`: whether there is something newer is not known.
 */
export type UpdatesCard = 'going' | 'asleep' | 'failed' | 'new' | 'hand' | 'fresh' | 'unread';

export const giverOf = (row: HomeUpdateDevice, view: HomeUpdates): HomeUpdateDevice | undefined => view.devices.find((device) => device.id === row.giver);

/** The sleeping computer this device waits for: itself, or the one that gives a speaker its version. */
export function sleeperOf(row: HomeUpdateDevice, view: HomeUpdates): HomeUpdateDevice | undefined {
    if (!row.to || !['new', 'waits', 'asleep'].includes(row.state)) return undefined;
    const of = row.state === 'asleep' ? row : giverOf(row, view);
    return of?.state === 'asleep' ? of : undefined;
}

export function cardOf(view: HomeUpdates): UpdatesCard {
    const some = (has: (row: HomeUpdateDevice) => boolean) => view.devices.some(has);
    if (some((row) => row.state === 'going' || (row.state === 'waits' && !sleeperOf(row, view)))) return 'going';
    if (view.run && some((row) => !!sleeperOf(row, view))) return 'asleep';
    if (some((row) => row.state === 'failed')) return 'failed';
    if (some((row) => row.state === 'new' && !sleeperOf(row, view))) return 'new';
    if (some((row) => !!sleeperOf(row, view))) return 'asleep';
    if (some((row) => row.state === 'hand')) return 'hand';
    return view.feed && (view.error || !view.checkedAt) ? 'unread' : 'fresh';
}

/** «Обновить всё» goes, or a device puts the new version in by itself. */
export const goes = (view: HomeUpdates | null | undefined): boolean => !!view && (!!view.run || view.devices.some((row) => row.state === 'going'));

/** The devices «Обновить всё» takes, in their order: they wear a number while there is more than one. */
export const inTurn = (view: HomeUpdates): HomeUpdateDevice[] =>
    view.devices.filter((row) => ['waits', 'going', 'done', 'failed'].includes(row.state) || (!!row.to && (row.state === 'new' || row.state === 'asleep')));

/** The ones that still get it. */
export const leftOf = (view: HomeUpdates): HomeUpdateDevice[] => inTurn(view).filter((row) => row.state !== 'done');

/** Whether the dots show: there is something newer, whatever goes with it now. */
export const offersOf = (view: HomeUpdates | null | undefined): string | null => (view && !['fresh', 'unread'].includes(cardOf(view)) ? (view.version ?? null) : null);

/**
 * The gateway that was asked does not answer while an update goes: the device that put the new version in starts again
 * with it. Its row says so, the rest stays as it was seen last.
 */
export const whileAway = (view: HomeUpdates): HomeUpdates => ({
    ...view,
    devices: view.devices.map((row) => (row.state === 'going' ? { ...row, stage: 'restart', percent: undefined } : row)),
});

/** A device as the list names it. */
export type NamedDevice = Pick<HomeUpdateDevice, 'id' | 'kind' | 'name' | 'os'>;

/** What there is to put the list together from in a window through the pass. */
export interface Pieces {
    /** The hub's own status; null: it is away. */
    hub: UpdateStatus | null;
    /** This computer's, past the pass. */
    own: UpdateStatus | null;
    /** A speaker's: as this computer, which gives it its version, knows it. */
    station: StationGatewayView | null;
}

const percentOf = (status: UpdateStatus): number | undefined => {
    const { stage, done, total } = status.progress ?? { stage: 'download', done: 0 };
    return stage === 'download' && total ? Math.floor((Math.min(done, total) / total) * 100) : undefined;
};

/** A device by what its own gateway says of releases. */
function told(device: NamedDevice, status: UpdateStatus): HomeUpdateDevice {
    const row = { ...device, version: status.current, to: status.available?.version };
    if (status.trial) return { ...row, state: 'fresh', to: undefined, trial: status.trial };
    if (status.installing) return { ...row, state: 'going', stage: status.progress?.stage ?? 'download', percent: percentOf(status) };
    if (!status.available) return { ...row, state: 'fresh' };
    if (!status.canInstall && !status.canInstallAlone) return { ...row, state: 'hand', why: status.hint };
    // An older gateway does not say what failed, the release or the look into the feed: its words stand under the list.
    return { ...row, state: status.failed && status.error ? 'failed' : 'new', why: status.error };
}

/** A speaker by what the computer that updates it says: only from it does the new version come. */
function given(row: HomeUpdateDevice, station: StationGatewayView, seen: string | undefined, giver: string): HomeUpdateDevice {
    const live = station.live;
    const step = stationUpdateStep(station, seen);
    const speaker = { ...row, giver };
    if (row.state === 'going' || row.trial) return speaker;
    if (live.updating) {
        const sends = live.sent !== 100;
        return { ...speaker, state: 'going', to: row.to ?? station.payload.version, stage: sends ? 'send' : 'install', percent: sends ? live.sent : undefined, why: live.updateNote };
    }
    switch (step?.kind) {
        case 'follows':
            return { ...speaker, state: 'waits', to: step.version };
        case 'blocked':
            return { ...speaker, state: 'hand', to: step.version, why: step.why };
        case 'send':
        case 'computerFirst':
        case 'ask':
            return live.updateError ? { ...speaker, state: 'failed', to: step.version, why: live.updateError } : { ...speaker, state: 'new', to: step.version };
        default:
            return { ...speaker, state: live.reachable ? 'fresh' : 'unknown', to: undefined };
    }
}

/**
 * The list for a hub that has none of its own, a release older than this window, and while the hub is away: this computer
 * and the hub, by the two sources there were before. The computer that gives the hub's speaker its version goes first.
 */
export function pieced({ hub, own, station }: Pieces, names: { hub: NamedDevice; own: NamedDevice }): HomeUpdates {
    const mine = own ? told(names.own, own) : null;
    let centre: HomeUpdateDevice = hub ? told(names.hub, hub) : { ...names.hub, version: station?.version, state: 'unknown' };
    if (station && (hub || station.live.updating)) centre = given(centre, station, hub?.available?.version, names.own.id);
    centre.hub = true;
    const devices = [mine, centre].filter((row): row is HomeUpdateDevice => !!row);
    const statuses = [own, hub].filter((status): status is UpdateStatus => !!status);
    const release = statuses.map((status) => status.available).find((offer) => !!offer) ?? statuses.map((status) => status.latest).find((offer) => !!offer);
    const newer = devices.filter((row) => row.state !== 'fresh').flatMap((row) => row.to ?? []);
    const failed = statuses.length > 0 && statuses.every((status) => status.feed && !!status.error && !status.failed && !status.available);
    return {
        version: newer.reduce<string | undefined>((one, other) => (one && notOlder(one, other) ? one : other), undefined),
        notes: release?.notes,
        date: release?.date,
        critical: statuses.some((status) => !!status.available?.critical),
        auto: statuses.some((status) => !!status.available?.critical && !!status.autoCritical),
        feed: statuses.some((status) => status.feed),
        checkedAt: statuses.map((status) => status.checkedAt).reduce((one, other) => (other && (!one || other > one) ? other : one), undefined),
        error: failed ? statuses[0].error : undefined,
        devices,
        speaker: station && hub ? { id: names.hub.id, auto: station.record?.autoUpdate, alone: !!hub.canInstallAlone && !!hub.available } : undefined,
    };
}

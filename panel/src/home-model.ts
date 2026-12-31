// Устройства дома без DOM (docs/plans/home-and-devices.md, этап 1): какое из них «это», какое просят адресом, сколько их
// и какой точкой их рисовать. Берут home-devices.ts и экраны устройств; проверяет panel-check.

import type { CatalogPlace, HomeDevice, HomeDevices } from './api';

/** The names an address may use for a device whose id its writer does not know: this one, the hub, the speaker. */
export const THIS = 'this';
export const HUB = 'hub';
export const SPEAKER = 'speaker';

/**
 * Whether the home has more than one device (docs/plans/hub-and-devices.md, rule 6): a speaker, a computer, a server, a
 * phone. A cloud and the home's relay are nobody's device. A home with one device sees no label, no «хаб», no «Турбо».
 */
export function severalDevices(view: HomeDevices | undefined): boolean {
    return (view?.devices ?? []).filter((device) => device.kind !== 'cloud' && !device.relay).length > 1;
}

/** The devices as the list of the settings has them: the one the person sits at first, then as the hub gives them. */
export function listedDevices(view: HomeDevices | undefined, mine: string | undefined): HomeDevice[] {
    const devices = view?.devices ?? [];
    return [...devices.filter((device) => device.id === mine), ...devices.filter((device) => device.id !== mine)];
}

/**
 * The device an address asks for: its id, or one of the names above. `speaker` is the speaker the hub runs on, else the
 * first one of the home. Nothing when the home has no such device.
 */
export function askedDevice(asked: string, view: HomeDevices | undefined, mine: string | undefined): string | undefined {
    if (asked === THIS) return mine;
    if (asked === HUB) return view?.centre;
    if (asked !== SPEAKER) return asked;
    const speakers = (view?.devices ?? []).filter((device) => device.kind === 'station');
    return (speakers.find((device) => device.id === view?.centre) ?? speakers[0])?.id;
}

/**
 * Устройство, на котором открыт пульт. Того, кто спросил по своей связи (телефон в приложении, Турбо), помечает сам
 * центр (`asking`). В окне дома на компьютере (`?via=`) — компьютер, по id его шлюза (`own` — его /health мимо прохода;
 * пока не прочитан — никакое). Пульт, открытый на самом центре (адрес 127.0.0.1 — окно приложения у компьютера-центра),
 * — центр. В браузере телефона или другого компьютера «этого» устройства нет.
 */
export function thisDeviceOf(view: HomeDevices | undefined, own: string | null | undefined, via: boolean, local = false): HomeDevice | undefined {
    if (!view) return undefined;
    const asking = view.devices.find((device) => device.asking);
    if (asking) return asking;
    if (via) return own ? view.devices.find((device) => device.gatewayId === own) : undefined;
    if (!local) return undefined;
    // Сначала — по id своего шлюза, потом — тот, кто ответил: список отдаёт центр, и его строка («itself») идёт первой.
    // Одним `find` по «или» окно приложения на компьютере-Турбо находило центр, а не себя — у Mac не было «Этот
    // компьютер» (проверка начисто 18.11, пп. 29, 32).
    return (own ? view.devices.find((device) => device.gatewayId === own) : undefined) ?? view.devices.find((device) => device.itself);
}

/** Точка связи: на связи — зелёная; переподключается или ещё не знаем — жёлтая; спит, не на связи, выключен — серая. */
export function dotOf(device: HomeDevice): 'ok' | 'warn' | 'off' {
    if (device.state === 'online') return 'ok';
    if (device.state === 'reconnecting' || device.state === 'unknown') return 'warn';
    return 'off';
}

/**
 * Где в этом доме будет работать пакет с таким местом (docs/plans/home-and-devices.md, этап 5а): плагин — в центре;
 * приложение для компьютера — у компьютера-центра или у первого компьютера-Турбо; приложение для колонки — у
 * колонки-центра; служба в сети — нигде в доме. Нет такого устройства — чего не хватает.
 */
export function placeDevice(place: CatalogPlace | null | undefined, view: HomeDevices | undefined): { device?: HomeDevice; missing?: 'computer' | 'station'; network?: true } {
    if (!place || !view) return {};
    const centre = view.devices.find((device) => device.id === view.centre);
    if (place === 'network') return { network: true };
    if (place === 'gateway') return centre ? { device: centre } : {};
    if (place === 'computer') {
        if (centre?.kind === 'computer') return { device: centre };
        const turbo = view.devices.find((device) => device.kind === 'computer' && device.roles.includes('turbo'));
        return turbo ? { device: turbo } : { missing: 'computer' };
    }
    if (centre?.kind === 'station') return { device: centre };
    const station = view.devices.find((device) => device.kind === 'station');
    return station ? { device: station } : { missing: 'station' };
}

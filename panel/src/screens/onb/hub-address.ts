// The hub's address as a person types it in the first steps (docs/plans/self-host.md, stage 1). No DOM here:
// scripts/panel-check.ts checks it.

/** Where a hub listens when its port was not changed: on a computer or a server, and on a speaker. */
export const HUB_PORTS = [7780, 8790] as const;

/** A typed hub: the port only when it was written. */
export interface HubTyped {
    address: string;
    port?: number;
}

/**
 * A hub as a person types it: `100.101.102.103`, `hub.lan:7780`, `[fd7a::1]:7780`, or the panel's own address
 * (`http://100.101.102.103:7780/panel`). The port as written, else none: a hub on a computer or a server answers at
 * 7780 and one on a speaker at 8790 (`HUB_PORTS`), and a person knows neither. Null when it is no address: the gateway
 * checks the rest.
 */
export function hubAddress(text: string): HubTyped | null {
    let rest = text.trim().replace(/^[a-z]+:\/\//i, '');
    rest = rest.split(/[/?#]/)[0] ?? '';
    if (!rest) return null;
    let address = rest;
    let port: number | undefined;
    const bracketed = /^\[([0-9a-f:.]+)\](?::(\d+))?$/i.exec(rest);
    if (bracketed) {
        address = bracketed[1];
        if (bracketed[2]) port = Number(bracketed[2]);
    } else if ((rest.match(/:/g) ?? []).length === 1) {
        const [host, number] = rest.split(':');
        address = host;
        port = Number(number);
    }
    if (port !== undefined && (!Number.isInteger(port) || port < 1 || port > 65535)) return null;
    if (!/^[0-9a-z.:-]+$/i.test(address)) return null;
    return port === undefined ? { address } : { address, port };
}

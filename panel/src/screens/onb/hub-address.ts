// The hub's address as a person types it in the first steps (docs/plans/self-host.md, stage 1). No DOM here:
// scripts/panel-check.ts checks it.

/**
 * A hub as a person types it: `100.101.102.103`, `hub.lan:7780`, `[fd7a::1]:7780`, or the panel's own address
 * (`http://100.101.102.103:7780/panel`). The port is 7780, the gateway's own, unless another is written. Null when it
 * is no address: the gateway checks the rest.
 */
export function hubAddress(text: string): { address: string; port: number } | null {
    let rest = text.trim().replace(/^[a-z]+:\/\//i, '');
    rest = rest.split(/[/?#]/)[0] ?? '';
    if (!rest) return null;
    let address = rest;
    let port = 7780;
    const bracketed = /^\[([0-9a-f:.]+)\](?::(\d+))?$/i.exec(rest);
    if (bracketed) {
        address = bracketed[1];
        if (bracketed[2]) port = Number(bracketed[2]);
    } else if ((rest.match(/:/g) ?? []).length === 1) {
        const [host, number] = rest.split(':');
        address = host;
        port = Number(number);
    }
    if (!Number.isInteger(port) || port < 1 || port > 65535) return null;
    if (!/^[0-9a-z.:-]+$/i.test(address)) return null;
    return { address, port };
}

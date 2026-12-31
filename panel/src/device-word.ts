// What a device is called (docs/plans/hub-and-devices.md, «Words»): a Mac is «Мак», a computer with Windows or Linux and
// one whose system is not known is «компьютер», a speaker is «колонка», a phone is «телефон». The word goes by the
// device's own system, never by the browser's: this computer's is told by its own gateway.
//
// No imports and no texts here: the dictionaries (i18n/index.ts) and scripts/panel-check.ts take it as it is.

export type Os = 'mac' | 'windows' | 'linux';

export type DeviceWord = 'mac' | 'computer' | 'speaker' | 'phone';

/** The system of the keyboard in front of the person: the browser's. A key's name goes by it, a device's never does. */
export function keyboardOs(): Os {
    if (typeof navigator === 'undefined') return 'linux';
    const names = `${navigator.platform ?? ''} ${navigator.userAgent ?? ''}`;
    if (/Mac|iPhone|iPad/i.test(names)) return 'mac';
    return /Win/i.test(names) ? 'windows' : 'linux';
}

/** A Mac's keyboard: elsewhere the right Alt types letters by itself in many languages, so it is not offered alone. */
export function macKeyboard(): boolean {
    return keyboardOs() === 'mac';
}

let told: Os | null = null;

/**
 * «Этот компьютер» is the one whose gateway gave this page: in the app and in a hub's panel opened through it, the
 * computer in front of the person. It names its system before the first drawing (`GET /api/v1/language`); a speaker and
 * an older gateway name none.
 */
export function tellOwnOs(os: string | null | undefined): void {
    told = os === 'mac' || os === 'windows' || os === 'linux' ? os : null;
}

/**
 * This computer's system: as its gateway told it, else the browser's. A phone and a tablet name themselves a Mac too,
 * and where nothing was told the hub is a speaker: the words stay the common ones there.
 */
export function ownOs(): Os {
    if (told) return told;
    return typeof navigator !== 'undefined' && navigator.maxTouchPoints > 1 ? 'linux' : keyboardOs();
}

export function thisIsMac(): boolean {
    return ownOs() === 'mac';
}

/** A device's word by its kind and, of a computer, its system. A computer that did not name its system is «компьютер». */
export function wordOf(device: { kind: string; os?: string | null }): DeviceWord {
    if (device.kind === 'station') return 'speaker';
    if (device.kind === 'phone') return 'phone';
    return device.os === 'mac' ? 'mac' : 'computer';
}

/** Two whole phrases of one place, one for each word; anything but a Mac takes the common one. */
export interface PairOf<T> {
    mac: T;
    computer: T;
}

export function pairOf<T>(pair: PairOf<T>, word: DeviceWord): T {
    return word === 'mac' ? pair.mac : pair.computer;
}

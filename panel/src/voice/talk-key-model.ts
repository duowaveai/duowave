// The talk key's pure logic (voice/talk-key.ts holds the choice itself): which keys there are, a modifier alone, the names
// shared with the gateway. No DOM and no texts: scripts/panel-check.ts checks it in node.

export interface TalkKey {
    /** `KeyboardEvent.code`: место клавиши, а не буква — ⌥ на Mac меняет букву (⌥A — «å»). */
    code: string;
    alt: boolean;
    ctrl: boolean;
    meta: boolean;
    shift: boolean;
}

/** ⌥Пробел: needs no permission; the usual key off a Mac, and beside the right ⌥ until a key is chosen. */
export const SPARE_TALK_KEY: TalkKey = { code: 'Space', alt: true, ctrl: false, meta: false, shift: false };

/** The right modifiers that may be the talk key alone (`LONE_TALK_KEYS`, settings/definitions.rs), and their marks. */
export const LONE_MARKS: Record<string, string> = { AltRight: '⌥', MetaRight: '⌘', ControlRight: '⌃' };

export function loneKey(code: string): TalkKey {
    return { code, alt: false, ctrl: false, meta: false, shift: false };
}

/** The key is a modifier alone. */
export function isLone(key: TalkKey): boolean {
    return key.code in LONE_MARKS;
}

/** A Mac's keyboard: elsewhere the right Alt types letters by itself in many languages, so it is not offered alone. */
export function macKeyboard(): boolean {
    return typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform || navigator.userAgent);
}

export function usualTalkKey(mac: boolean): TalkKey {
    return mac ? loneKey('AltRight') : SPARE_TALK_KEY;
}

export function same(a: TalkKey, b: TalkKey): boolean {
    return a.code === b.code && a.alt === b.alt && a.ctrl === b.ctrl && a.meta === b.meta && a.shift === b.shift;
}

/** What a press says of the modifiers held. */
type Held = Pick<KeyboardEvent, 'code' | 'altKey' | 'ctrlKey' | 'metaKey' | 'shiftKey'>;

/** A modifier besides the one this event is about is held. */
export function othersHeld(event: Held): boolean {
    const held = [event.altKey, event.ctrlKey, event.metaKey, event.shiftKey].filter(Boolean).length;
    return held > (event.code in LONE_MARKS ? 1 : 0);
}

/** How long a modifier alone is held before the microphone opens (`HOLD`, crates/duowave-dictation/src/talk.rs). */
export const LONE_HOLD_MS = 200;

/** What the presses of a modifier alone do. */
export interface LoneActs {
    press: () => void;
    release: (heldMs: number) => void;
    /** Another key came after the microphone opened: what it heard is dropped. */
    drop: () => void;
}

/** The presses of a modifier alone: a tap, a hold, or a letter typed with it. `later` runs a job after ms (for tests). */
export function lonePress(
    acts: LoneActs,
    later: (job: () => void, ms: number) => void = (job, ms) => void window.setTimeout(job, ms),
): { down: (now: number) => void; up: (now: number) => void; other: () => void; isDown: () => boolean } {
    let press: { at: number; open: boolean } | null = null;
    return {
        down: (now) => {
            const mine = { at: now, open: false };
            press = mine;
            later(() => {
                if (press !== mine) return;
                mine.open = true;
                acts.press();
            }, LONE_HOLD_MS);
        },
        up: (now) => {
            if (!press) return;
            const { at, open } = press;
            press = null;
            if (!open) acts.press();
            acts.release(now - at);
        },
        other: () => {
            const open = press?.open;
            press = null;
            if (open) acts.drop();
        },
        isDown: () => !!press,
    };
}

/** F1…F24: им модификатор не нужен — текст ими не набирают. */
export const functionKey = (code: string): boolean => /^F([1-9]|1\d|2[0-4])$/.test(code);

/** Клавиша пульта как её называет шлюз (`Alt+Space`, `AltRight`); не каждая годится для всех программ — тогда null. */
export function keyName(key: TalkKey): string | null {
    if (isLone(key)) return key.code;
    const code = key.code;
    const name = code === 'Space'
        ? 'Space'
        : /^Key[A-Z]$/.test(code)
          ? code.slice(3)
          : /^Digit[0-9]$/.test(code)
            ? code.slice(5)
            : /^F[0-9]{1,2}$/.test(code)
              ? code
              : null;
    if (!name) return null;
    const parts = [key.ctrl && 'Control', key.alt && 'Alt', key.shift && 'Shift', key.meta && 'Command'].filter(Boolean) as string[];
    if (!parts.length) return null;
    return [...parts, name].join('+');
}

/** The key by the gateway's name; null for a name the panel does not know. */
export function keyFromName(name: string): TalkKey | null {
    if (name in LONE_MARKS) return loneKey(name);
    const parts = name.split('+').map((part) => part.trim());
    const last = parts.pop() ?? '';
    const code = /^[A-Z]$/.test(last) ? `Key${last}` : /^[0-9]$/.test(last) ? `Digit${last}` : last === 'Space' || functionKey(last) ? last : null;
    if (!code) return null;
    const has = (...names: string[]): boolean => parts.some((part) => names.includes(part));
    return {
        code,
        alt: has('Alt', 'Option'),
        ctrl: has('Control', 'Ctrl'),
        meta: has('Command', 'Cmd', 'Super'),
        shift: has('Shift'),
    };
}

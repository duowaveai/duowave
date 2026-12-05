// Dictation's pure logic (docs/plans/dictation.md, Д6 and Д7): what the pill shows after each event of the stream, the
// key as the app reads it, the level as bars. No DOM and no texts: the pill page and the settings page draw it, and
// scripts/panel-check.ts checks it in node.

import type { DictationEnding, DictationEvent } from '../api';

/** How long the page keeps a dictation's last line. The app hides the window after the same time (2 s, 4 s for a
 * problem: crates/duowave-pc/src/dictation/mod.rs); the page clears itself anyway, so a window shown again for the next
 * dictation never flashes the old line. */
export const DONE_FOR_MS = 2_000;
export const PROBLEM_FOR_MS = 4_000;
/** Esc or the ✕: the pill only nods. */
export const CANCELLED_FOR_MS = 1_500;
/** The test's «Готово, текст в настройках»: the app hides the window 2 s after a test too. */
export const TRIED_FOR_MS = DONE_FOR_MS;

export type PillPhase = 'idle' | 'listening' | 'finishing' | 'done' | 'tried';

export interface PillState {
    phase: PillPhase;
    handsFree: boolean;
    trying: boolean;
    /** When the microphone opened (ms): the hands-free timer counts from it. */
    since: number;
    /** The microphone's level, dBFS (−60 is silence). */
    level: number;
    /** The text so far. */
    text: string;
    /** When the ceiling comes (ms); 0: not near. */
    soonUntil: number;
    /** A chosen microphone was not there, the automatic one listens. */
    fellBack: boolean;
    ending?: DictationEnding;
    /** Until when the last line stays (ms). */
    until: number;
}

export const SILENCE_DB = -60;

export const PILL_IDLE: PillState = {
    phase: 'idle',
    handsFree: false,
    trying: false,
    since: 0,
    level: SILENCE_DB,
    text: '',
    soonUntil: 0,
    fellBack: false,
    until: 0,
};

/** Endings after which the text went into the field or waits in the clipboard (`Ending::delivered`). */
const DELIVERED: ReadonlySet<DictationEnding> = new Set<DictationEnding>([
    'inserted',
    'inserted_kept',
    'copied',
    'field_changed',
    'no_permission',
    'elevated',
    'paste_by_hand',
]);

export function delivered(ending: DictationEnding): boolean {
    return DELIVERED.has(ending);
}

/** How the pill marks an ending: in the field, in the clipboard, nothing went in, or dropped on purpose. */
export function endingKind(ending: DictationEnding): 'inserted' | 'clipboard' | 'problem' | 'quiet' {
    if (ending === 'inserted' || ending === 'inserted_kept') return 'inserted';
    if (ending === 'cancelled') return 'quiet';
    return delivered(ending) ? 'clipboard' : 'problem';
}

export function holdFor(ending: DictationEnding): number {
    if (ending === 'cancelled') return CANCELLED_FOR_MS;
    return delivered(ending) ? DONE_FOR_MS : PROBLEM_FOR_MS;
}

/** A dictation going on, when the page missed its start (the window opened after it, a lagging stream). */
function joined(state: PillState, now: number): PillState {
    if (state.phase === 'listening') return state;
    return { ...PILL_IDLE, phase: 'listening', since: now };
}

/** The pill after one event of the stream. */
export function pillNext(state: PillState, event: DictationEvent, now: number): PillState {
    switch (event.type) {
        case 'listening':
            // A held dictation that goes on hands-free says so again: its timer and its text stay.
            if (state.phase === 'listening') {
                return { ...state, handsFree: event.handsFree, trying: event.trying, fellBack: event.fellBack };
            }
            return {
                ...PILL_IDLE,
                phase: 'listening',
                handsFree: event.handsFree,
                trying: event.trying,
                fellBack: event.fellBack,
                since: now,
            };
        case 'level':
            if (state.phase === 'finishing') return state;
            return { ...joined(state, now), level: event.level };
        case 'text':
            if (state.phase === 'finishing') return { ...state, text: event.text };
            return { ...joined(state, now), text: event.text };
        case 'soon':
            return { ...joined(state, now), soonUntil: now + Math.max(0, event.left) * 1000 };
        case 'finishing':
            return { ...state, phase: 'finishing', soonUntil: 0 };
        case 'done':
            return { ...state, phase: 'done', ending: event.ending, soonUntil: 0, until: now + holdFor(event.ending) };
        case 'tried':
            return { ...state, phase: 'tried', text: event.text, soonUntil: 0, until: now + TRIED_FOR_MS };
    }
}

/** The pill at a moment: a last line that has been shown long enough is gone. */
export function pillAt(state: PillState, now: number): PillState {
    if ((state.phase === 'done' || state.phase === 'tried') && now >= state.until) return PILL_IDLE;
    return state;
}

// ─── «Попробовать» (the settings' test window) ───────────────────────────────────────────────────────────────────────

export type TriedEvent = Extract<DictationEvent, { type: 'tried' }>;

/** The test window: ready, «Говорить» pressed, listening with the words so far, thinking, its result, how it ended. */
export type TryState =
    | { phase: 'ready' }
    | { phase: 'starting' }
    | { phase: 'listening'; text: string }
    | { phase: 'thinking'; text: string }
    | { phase: 'result'; tried: TriedEvent }
    | { phase: 'ended'; ending: DictationEnding };

/** Whether the test listens or thinks now: closing the window drops it. */
export function tryGoing(state: TryState): boolean {
    return state.phase === 'starting' || state.phase === 'listening' || state.phase === 'thinking';
}

/** The test window after one event. A dictation that is not a test (another program, the key while the test was not
 * armed) is not the window's: it neither starts nor ends a test there. */
export function tryNext(state: TryState, event: DictationEvent): TryState {
    switch (event.type) {
        case 'listening':
            if (!event.trying) return state;
            return state.phase === 'listening' ? state : { phase: 'listening', text: '' };
        case 'text':
            return state.phase === 'listening' || state.phase === 'starting' ? { phase: 'listening', text: event.text } : state;
        case 'finishing':
            return state.phase === 'listening' ? { phase: 'thinking', text: state.text } : state;
        case 'tried':
            return { phase: 'result', tried: event };
        case 'done':
            return tryGoing(state) ? { phase: 'ended', ending: event.ending } : state;
        default:
            return state;
    }
}

/** Heights of the level bars, 0.15…1: the middle bar is the tallest. */
export function levelBars(level: number, count = 5): number[] {
    const loud = Math.min(1, Math.max(0, (level - SILENCE_DB) / -SILENCE_DB));
    const middle = (count - 1) / 2;
    return Array.from({ length: count }, (_, at) => {
        const shape = 1 - (Math.abs(at - middle) / (middle + 1)) * 0.6;
        return Math.max(0.15, Math.round(loud * shape * 100) / 100);
    });
}

/** A timer as mm:ss. */
export function clockOf(ms: number): string {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    const minutes = Math.floor(seconds / 60);
    return `${String(minutes).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
}

/** The end of the text that fits the pill: «…» and the last words, cut at a word. */
export function tailOf(text: string, max = 40): string {
    const clean = text.replace(/\s+/g, ' ').trim();
    if (clean.length <= max) return clean;
    const end = clean.slice(-max);
    const space = end.indexOf(' ');
    return `…${space >= 0 && space < max / 3 ? end.slice(space + 1) : end}`;
}

// ─── The key (crates/duowave-dictation/src/keyboard.rs, handy-keys' names) ──────────────────────────────────────────

export type DictationOs = 'mac' | 'windows' | 'linux';

/** A modifier alone that may be the key: one side of it, or fn. */
export type SideKey = 'AltRight' | 'MetaRight' | 'ControlRight' | 'Fn';

/** The modifiers alone each system offers: fn and ⌘ only on a Mac. */
export function sideKeys(os: DictationOs): SideKey[] {
    return os === 'mac' ? ['AltRight', 'MetaRight', 'ControlRight', 'Fn'] : ['AltRight', 'ControlRight'];
}

/** The key when none was chosen (`default_dictation_key`, settings/definitions.rs): a combination, no permission. */
export function defaultKey(os: DictationOs): string {
    return os === 'mac' ? 'Alt+Shift+Space' : 'Control+Shift+Space';
}

export type Modifier = 'Control' | 'Alt' | 'Shift' | 'Super' | 'Fn';

/** The spellings handy-keys reads, in any case, as one name each. */
const MODIFIER_NAMES: Record<string, Modifier> = {
    ctrl: 'Control',
    control: 'Control',
    opt: 'Alt',
    option: 'Alt',
    alt: 'Alt',
    shift: 'Shift',
    cmd: 'Super',
    command: 'Super',
    meta: 'Super',
    super: 'Super',
    win: 'Super',
    windows: 'Super',
    fn: 'Fn',
    function: 'Fn',
};

const SIDE_NAMES: Record<string, SideKey> = {
    altright: 'AltRight',
    alt_right: 'AltRight',
    optright: 'AltRight',
    opt_right: 'AltRight',
    optionright: 'AltRight',
    ropt: 'AltRight',
    ralt: 'AltRight',
    altgr: 'AltRight',
    metaright: 'MetaRight',
    meta_right: 'MetaRight',
    cmdright: 'MetaRight',
    cmd_right: 'MetaRight',
    commandright: 'MetaRight',
    rcmd: 'MetaRight',
    superright: 'MetaRight',
    winright: 'MetaRight',
    controlright: 'ControlRight',
    control_right: 'ControlRight',
    ctrlright: 'ControlRight',
    ctrl_right: 'ControlRight',
    rctrl: 'ControlRight',
    fn: 'Fn',
    function: 'Fn',
};

const ORDER: Modifier[] = ['Control', 'Alt', 'Shift', 'Super', 'Fn'];

/** The key's parts: a modifier alone (`side`), or the modifiers and the key of a combination. */
export interface KeyParts {
    side?: SideKey;
    modifiers: Modifier[];
    key?: string;
}

export function keyParts(text: string): KeyParts {
    const parts = text
        .split('+')
        .map((part) => part.trim())
        .filter(Boolean);
    if (parts.length === 1) {
        const side = SIDE_NAMES[parts[0].toLowerCase()];
        if (side) return { side, modifiers: [] };
    }
    const modifiers = new Set<Modifier>();
    let key: string | undefined;
    for (const part of parts) {
        const modifier = MODIFIER_NAMES[part.toLowerCase()];
        if (modifier) modifiers.add(modifier);
        else key = part;
    }
    return { modifiers: ORDER.filter((name) => modifiers.has(name)), key };
}

/** One key written two ways (`OptRight` and `AltRight`, `opt+shift+space` and `Alt+Shift+Space`) is the same key. */
export function sameKey(a: string, b: string): boolean {
    const one = keyParts(a);
    const two = keyParts(b);
    if (one.side || two.side) return one.side === two.side;
    return one.modifiers.join('+') === two.modifiers.join('+') && (one.key ?? '').toLowerCase() === (two.key ?? '').toLowerCase();
}

/**
 * `KeyboardEvent.code` → the key's name in the combination; null: a key that cannot be in it. Two readers take the
 * name: the gateway checks it with handy-keys (`DictationKey::parse`), the app registers it with global-hotkey
 * (desktop/src-tauri/src/hotkey.rs, `shortcut_of`). Only names both read: `[` and `` ` `` rather than handy's words, no
 * keypad (handy's «num0» is the digit row's 0), no § (global-hotkey has none).
 */
export function keyNameOf(code: string): string | null {
    const letter = /^Key([A-Z])$/.exec(code);
    if (letter) return letter[1];
    const digit = /^Digit(\d)$/.exec(code);
    if (digit) return digit[1];
    const fkey = /^F(\d{1,2})$/.exec(code);
    if (fkey && Number(fkey[1]) >= 1 && Number(fkey[1]) <= 24) return code;
    const named: Record<string, string> = {
        Space: 'Space',
        ArrowLeft: 'Left',
        ArrowRight: 'Right',
        ArrowUp: 'Up',
        ArrowDown: 'Down',
        Minus: 'Minus',
        Equal: 'Equal',
        BracketLeft: '[',
        BracketRight: ']',
        Backslash: 'Backslash',
        Semicolon: 'Semicolon',
        Quote: 'Quote',
        Comma: 'Comma',
        Period: 'Period',
        Slash: 'Slash',
        Backquote: '`',
        Home: 'Home',
        End: 'End',
        PageUp: 'PageUp',
        PageDown: 'PageDown',
        Insert: 'Insert',
    };
    return named[code] ?? null;
}

/** Keys that are only modifiers: a press of one alone waits for the rest of the combination. */
const MODIFIER_CODES = new Set([
    'AltLeft',
    'AltRight',
    'ControlLeft',
    'ControlRight',
    'MetaLeft',
    'MetaRight',
    'ShiftLeft',
    'ShiftRight',
    'Fn',
    'FnLock',
    'CapsLock',
    'OSLeft',
    'OSRight',
]);

/** F13–F20 type nothing: each may be the key alone (`QUIET_KEYS`). */
const quietKey = (name: string): boolean => /^F(1[3-9]|20)$/.test(name);

export interface Press {
    code: string;
    ctrlKey: boolean;
    altKey: boolean;
    shiftKey: boolean;
    metaKey: boolean;
}

/** Editing keys every program needs: the combination is kept from the other programs, and the dictation itself pastes
 * with ⌘V (Ctrl+V). */
const EDITING = new Set(['A', 'C', 'V', 'X', 'Z']);

/**
 * A press as the dictation's combination, or why it cannot be one: `types`, without ⌃, ⌥ or ⌘ (Ctrl, Alt, Win) the key
 * would type in the field; `editing`, ⌘ or Ctrl alone with A, C, V, X or Z (`pressed`: that combination); `unknown`, a
 * key the app does not watch.
 * null: only modifiers so far, the rest is to come.
 */
export type PressedKey = { key: string } | { problem: 'types' | 'unknown' } | { problem: 'editing'; pressed: string };

export function keyFromPress(press: Press): PressedKey | null {
    if (!press.code || MODIFIER_CODES.has(press.code)) return null;
    const name = keyNameOf(press.code);
    if (!name) return { problem: 'unknown' };
    const modifiers: Modifier[] = [];
    if (press.ctrlKey) modifiers.push('Control');
    if (press.altKey) modifiers.push('Alt');
    if (press.shiftKey) modifiers.push('Shift');
    if (press.metaKey) modifiers.push('Super');
    const held = press.ctrlKey || press.altKey || press.metaKey;
    if (!held) return quietKey(name) && !press.shiftKey ? { key: name } : { problem: 'types' };
    const key = [...modifiers, name].join('+');
    if (modifiers.length === 1 && (press.metaKey || press.ctrlKey) && EDITING.has(name)) return { problem: 'editing', pressed: key };
    return { key };
}

/** The languages a dictation may be in, besides the home's own (`duowave_hearing::language`). */
export const DICTATION_LANGUAGES = ['ru', 'en', 'uk', 'de', 'fr', 'es', 'it', 'pt', 'pl', 'tr', 'zh', 'ja'] as const;

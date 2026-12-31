// Dictation's pure logic (docs/plans/dictation.md, Д6 and Д7): what the pill shows after each event of the stream, the
// key as the app reads it, the level as bars. No DOM and no texts: the pill page and the settings page draw it, and
// scripts/panel-check.ts checks it in node.

import type { DictationEnding, DictationEvent } from '../api';

/** How long the page keeps a dictation's last line. The app hides the window after the same time (2 s, 4 s for a
 * problem: crates/duowave-pc/src/dictation/mod.rs); the page clears itself anyway, so a window shown again for the next
 * dictation never flashes the old line. */
export const DONE_FOR_MS = 2_000;
export const PROBLEM_FOR_MS = 4_000;
/** A line with a button is there long enough to press it: «Ещё раз» for a kept sound, a Mac's «Разрешить»
 * (`KEPT_SHOWN`). */
export const KEPT_FOR_MS = 10_000;
/** An earlier dictation that did not go in is named beside the one listening for this long. */
export const NOTE_FOR_MS = 3_000;
/** The microphone opens faster than this, or the pill says that it is opening. */
export const OPENING_SAID_MS = 250;
/** Esc or the ✕: the pill only nods. */
export const CANCELLED_FOR_MS = 1_500;
/** The test's «Готово, текст в настройках»: the app hides the window 2 s after a test too. */
export const TRIED_FOR_MS = DONE_FOR_MS;

export type PillPhase = 'idle' | 'opening' | 'listening' | 'finishing' | 'done' | 'tried';

export interface PillState {
    phase: PillPhase;
    handsFree: boolean;
    trying: boolean;
    /** When the microphone began to open, then when it heard (ms): the hands-free timer counts from the second. */
    since: number;
    /** The microphone's level as the bars show it. */
    wave: Wave;
    /** The text so far. */
    text: string;
    /** When the ceiling comes (ms); 0: not near. */
    soonUntil: number;
    /** A chosen microphone was not there, the automatic one listens. */
    fellBack: boolean;
    /** Dictations begun before this one that are still being recognised. */
    queue: number;
    /** An earlier one that did not go in, named until `noteUntil` (ms). */
    note?: DictationEnding;
    noteUntil: number;
    ending?: DictationEnding;
    /** The sound kept, for «Ещё раз». */
    kept?: string;
    /** Until when the last line stays (ms). */
    until: number;
}

export const PILL_IDLE: PillState = {
    phase: 'idle',
    handsFree: false,
    trying: false,
    since: 0,
    wave: { heard: [] },
    text: '',
    soonUntil: 0,
    fellBack: false,
    queue: 0,
    noteUntil: 0,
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

/** macOS did not let DuoWave type: the line has «Разрешить» on it. The other systems have nothing to allow there. */
export function mayAllow(ending: DictationEnding, mac: boolean): boolean {
    return mac && ending === 'no_permission';
}

export function holdFor(ending: DictationEnding, mac = false): number {
    if (ending === 'cancelled') return CANCELLED_FOR_MS;
    if (ending === 'kept' || mayAllow(ending, mac)) return KEPT_FOR_MS;
    return delivered(ending) ? DONE_FOR_MS : PROBLEM_FOR_MS;
}

/** A dictation going on, when the page missed its start (the window opened after it, a lagging stream). */
function joined(state: PillState, now: number): PillState {
    if (state.phase === 'listening' || state.phase === 'opening') return state;
    return { ...PILL_IDLE, phase: 'listening', since: now };
}

/** The pill after one event of the stream; `mac`: this computer is one. */
export function pillNext(state: PillState, event: DictationEvent, now: number, mac = false): PillState {
    switch (event.type) {
        case 'opening':
            // Gone hands-free while it opens: said again, the same dictation.
            return {
                ...PILL_IDLE,
                phase: 'opening',
                handsFree: event.handsFree,
                trying: event.trying,
                fellBack: event.fellBack,
                since: state.phase === 'opening' ? state.since : now,
                queue: state.phase === 'opening' ? state.queue : 0,
            };
        case 'queue': {
            if (state.phase === 'idle') return state;
            const missed = event.ending !== undefined && endingKind(event.ending) !== 'inserted' && event.ending !== 'cancelled';
            return { ...state, queue: event.left, ...(missed ? { note: event.ending, noteUntil: now + NOTE_FOR_MS } : {}) };
        }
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
                ...(state.phase === 'opening' ? { wave: state.wave, queue: state.queue, note: state.note, noteUntil: state.noteUntil } : {}),
            };
        case 'level': {
            if (state.phase === 'finishing') return state;
            const going = joined(state, now);
            return { ...going, wave: waveNext(going.wave, event.level) };
        }
        case 'text':
            if (state.phase === 'finishing') return { ...state, text: event.text };
            return { ...joined(state, now), text: event.text };
        case 'soon':
            return { ...joined(state, now), soonUntil: now + Math.max(0, event.left) * 1000 };
        case 'finishing':
            return { ...joined(state, now), phase: 'finishing', soonUntil: 0 };
        case 'done':
            return { ...state, phase: 'done', ending: event.ending, kept: event.kept, soonUntil: 0, until: now + holdFor(event.ending, mac) };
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
        case 'opening':
            return event.trying && state.phase !== 'listening' ? { phase: 'starting' } : state;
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

/** What the wave measures a sound against, dBFS: the room's noise and the voice's loud moments. */
export interface WaveScale {
    floor: number;
    top: number;
}

/** The wave: the last moments' loudness, 0…1, the newest first. */
export interface Wave {
    heard: number[];
    /** None until the first sound. */
    scale?: WaveScale;
}

/** Bars of the wave, an odd number: the middle one is now, the ones beside it a moment ago. */
export const WAVE_BARS = 7;
/** Below this there is no sound at all: a microphone's zeros. */
const NO_SOUND_DB = -90;
/** The room wavers by about this much over its floor: not a voice. */
const OVER_FLOOR_DB = 6;
/** The voice's loud moments are at least this far over the floor, so a silent room is not blown up to a voice. */
const LEAST_SPAN_DB = 20;

/**
 * The wave after one more level. A fixed scale left the bars hardly moving: speech is −45…−25 dBFS, less from a quiet
 * microphone, on a scale to 0. So it is measured against the room and the voice itself: the floor falls at once and
 * rises slowly, the top rises at once and falls slowly.
 */
export function waveNext(wave: Wave, db: number): Wave {
    const heard = (loud: number): number[] => [loud, ...wave.heard].slice(0, (WAVE_BARS + 1) / 2);
    if (db < NO_SOUND_DB) return { ...wave, heard: heard(0) };
    const was = wave.scale ?? { floor: Math.min(-45, Math.max(-70, db)), top: -40 };
    // About twenty levels a second: the floor rises by a dB a second, the top falls by two.
    const floor = Math.min(-40, db < was.floor ? was.floor + (db - was.floor) * 0.3 : was.floor + 0.05);
    const top = Math.max(floor + LEAST_SPAN_DB, db > was.top ? db : was.top - 0.1);
    const loud = (db - floor - OVER_FLOOR_DB) / (top - floor - OVER_FLOOR_DB);
    return { heard: heard(Math.min(1, Math.max(0, loud))), scale: { floor, top } };
}

/** Heights of the bars, 0.14…1: the voice begins in the middle and runs to both ends, a little lower there. */
export function waveBars(wave: Wave): number[] {
    const middle = (WAVE_BARS - 1) / 2;
    return Array.from({ length: WAVE_BARS }, (_, at) => {
        const away = Math.abs(at - middle);
        const loud = (wave.heard[away] ?? 0) ** 0.7 * (1 - away * 0.12);
        return Math.round((0.14 + loud * 0.86) * 100) / 100;
    });
}

/** A timer as mm:ss. */
export function clockOf(ms: number): string {
    const seconds = Math.max(0, Math.floor(ms / 1000));
    const minutes = Math.floor(seconds / 60);
    return `${String(minutes).padStart(2, '0')}:${String(seconds % 60).padStart(2, '0')}`;
}

/** What stays of the text before the new words: more than the pill shows. */
const RUN_BEFORE = 80;
/** The most new words that run: a piece without a pause is about this long. */
const RUN_FRESH = 240;

/** The running line after more was recognised: the words that stood there and the new ones after them. A piece joined to
 * the one before may change its end (a full stop goes): what changed is new too. */
export function runOf(before: string, after: string): { stood: string; fresh: string } {
    const clean = (text: string): string => text.replace(/\s+/g, ' ').trim();
    const [was, now] = [clean(before), clean(after)];
    let same = 0;
    while (same < was.length && was[same] === now[same]) same++;
    return { stood: now.slice(Math.max(0, same - RUN_BEFORE), same), fresh: now.slice(Math.max(same, now.length - RUN_FRESH)) };
}

/** How long the line runs over `px`: at a reader's pace, faster when much came at once. */
export function runMs(px: number): number {
    return Math.min(4_000, Math.max(200, (px / 160) * 1000));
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
    return os === 'mac' ? 'Alt+Space' : 'Control+Shift+Space';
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

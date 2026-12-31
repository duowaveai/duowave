// Dictation in the panel (docs/plans/dictation.md, Д6 and Д7): what this computer's gateway says of it, read once and
// kept for every screen; the stream of its events, followed again after a drop; the words of its endings and its key.
// The routes answer only a caller on this computer with the settings right, and dictation exists only when the DuoWave
// app gave its hands (`app`): «Настройки» → «Диктовка» shows only then.

import { useEffect, useRef, useState } from 'preact/hooks';

import {
    ApiError,
    type DictationEnding,
    type DictationEvent,
    type DictationSettings,
    type DictationView,
    api,
    dictationEvents,
} from '../api';
import { macKeyboard } from '../device-word';
import { tr } from '../i18n';
import { TOP_VIA, VIA } from '../via';
import { type DictationOs, type Modifier, type SideKey, keyParts } from './dictation-model';

let view: DictationView | null = null;
let reading: Promise<DictationView | null> | null = null;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** A station's page through the pass, in a frame, is about the station: dictation is this computer's own. */
const ELSEWHERE = !!VIA && !TOP_VIA;

/** Whether «Настройки» shows «Диктовка»: the app here gave its hands, and its gateway lets this caller in. */
export function dictationShown(): boolean {
    return !ELSEWHERE && !!view?.app;
}

/** What the gateway says now. A refusal (another computer, no settings right, a gateway without dictation) hides the
 * page; a gateway that did not answer keeps what was known. */
export function readDictation(): Promise<DictationView | null> {
    if (ELSEWHERE) return Promise.resolve(null);
    reading ??= api
        .dictation()
        .then(
            (next) => (view = next),
            (error) => {
                if (error instanceof ApiError && error.status >= 400 && error.status < 500) view = null;
                return view;
            },
        )
        .finally(() => {
            reading = null;
            tell();
        });
    return reading;
}

/** A view a change answered with. */
export function setDictationView(next: DictationView): void {
    view = next;
    tell();
}

/** What the gateway says of dictation, for a screen: read on the first look, drawn again on each change. */
export function useDictation(): DictationView | null {
    const [now, setNow] = useState(view);
    useEffect(() => {
        const listener = () => setNow(view);
        listeners.add(listener);
        void readDictation();
        return () => void listeners.delete(listener);
    }, []);
    return now;
}

/** For the list of «Настройки»: draws it again when «Диктовка» comes or goes. */
export function useDictationShown(): boolean {
    const [shown, setShown] = useState(dictationShown());
    useEffect(() => {
        const listener = () => setShown(dictationShown());
        listeners.add(listener);
        if (!view) void readDictation();
        return () => void listeners.delete(listener);
    }, []);
    return shown;
}

let saving: Promise<unknown> = Promise.resolve();

/** The settings with a change: the gateway takes the whole object and answers with the new view. One change at a time,
 * each on the view the one before answered with: two switches flipped quickly both stay. */
export function saveDictation(change: Partial<DictationSettings>): Promise<DictationView> {
    const run = saving.then(async () => {
        const base = view?.settings;
        if (!base) throw new ApiError(409, tr.dictation.notHere);
        const next = await api.setDictation({ ...base, ...change });
        setDictationView(next);
        return next;
    });
    saving = run.catch(() => undefined);
    return run;
}

/** The key set now rests while the key window records a new one (`POST /pause`), or works again. In the same queue as
 * the changes: a new key is saved before the pause ends, so the answer tells whether the new key works. A refusal (an
 * older gateway, no app) changes nothing: the gateway ends a pause by itself after a minute. */
export function pauseDictationKey(paused: boolean): Promise<void> {
    const run = saving.then(async () => setDictationView(await api.pauseDictation(paused)));
    saving = run.catch(() => undefined);
    return run.catch(() => undefined);
}

/** The stream of dictation's events until `signal` aborts. A drop or a refusal is followed again: after 1 s, then up to
 * 5 s apart, at once when the page comes into view. `opened`: each time the gateway takes the stream (a page may read
 * what it missed meanwhile). */
export function followDictation(onEvent: (event: DictationEvent) => void, signal: AbortSignal, opened?: () => void): Promise<void> {
    return followStream(dictationEvents, onEvent, signal, opened);
}

/** A stream of this computer's gateway (dictation's, call notes'), followed again after a drop as dictation's is. */
export async function followStream<T>(
    read: (onEvent: (event: T) => void, signal: AbortSignal, opened?: () => void) => Promise<void>,
    onEvent: (event: T) => void,
    signal: AbortSignal,
    opened?: () => void,
): Promise<void> {
    let wait = 1_000;
    while (!signal.aborted) {
        try {
            await read(onEvent, signal, () => {
                wait = 1_000;
                opened?.();
            });
        } catch {
            // Dropped, refused or not signed in yet: again after a pause.
        }
        if (signal.aborted) return;
        await new Promise<void>((resolve) => {
            const done = (): void => {
                window.clearTimeout(timer);
                signal.removeEventListener('abort', done);
                document.removeEventListener('visibilitychange', shown);
                resolve();
            };
            const shown = (): void => {
                if (document.visibilityState === 'visible') done();
            };
            const timer = window.setTimeout(done, wait);
            signal.addEventListener('abort', done);
            document.addEventListener('visibilitychange', shown);
        });
        wait = Math.min(5_000, wait * 2);
    }
}

/** Dictation's events for a screen while `on`. */
export function useDictationEvents(onEvent: (event: DictationEvent) => void, on = true, opened?: () => void): void {
    const handler = useRef(onEvent);
    handler.current = onEvent;
    const open = useRef(opened);
    open.current = opened;
    useEffect(() => {
        if (!on) return;
        const stop = new AbortController();
        void followDictation((event) => handler.current(event), stop.signal, () => open.current?.());
        return () => stop.abort();
    }, [on]);
}

/** A Mac's keys (⌘Z, ⌥): by the gateway's word, else by the browser's. */
export function macHere(): boolean {
    return view ? view.os === 'mac' : macKeyboard();
}

/** What the pill says of how a dictation ended (docs/plans/dictation.md, «How it will look»). */
export function endingLine(ending: DictationEnding, mac: boolean): string {
    const t = tr.dictation;
    switch (ending) {
        case 'inserted':
            return t.endInserted(mac);
        case 'inserted_kept':
            return t.endInsertedKept;
        case 'copied':
            return t.endCopied;
        case 'password_field':
            return t.endPassword;
        case 'field_changed':
            return t.endFieldChanged;
        case 'no_permission':
            return t.endNoPermission;
        case 'elevated':
            return t.endElevated;
        case 'paste_by_hand':
            return t.endPasteByHand(mac);
        case 'failed':
            return t.endFailed;
        case 'nothing_heard':
            return t.endNothingHeard;
        case 'cancelled':
            return t.endCancelled;
        case 'no_home':
            return t.endNoHome;
        case 'not_ready':
            return t.endNotReady;
        case 'no_cloud':
            return t.endNoCloud;
        case 'cloud_closed':
            return t.endCloudClosed;
        case 'no_microphone':
            return t.endNoMicrophone;
        case 'recognition_failed':
            return t.endRecognitionFailed;
        case 'kept':
            return t.endKept;
    }
}

const MAC_MARKS: Record<Modifier, string> = { Control: '⌃', Alt: '⌥', Shift: '⇧', Super: '⌘', Fn: 'fn' };

function pcMark(modifier: Modifier, os: DictationOs): string {
    if (modifier === 'Control') return 'Ctrl';
    if (modifier === 'Super') return os === 'windows' ? 'Win' : 'Super';
    return modifier;
}

/** A key of a combination as it is printed on the keyboard. */
function keyName(name: string): string {
    const lower = name.toLowerCase();
    if (lower === 'space') return tr.voiceInput.keySpace;
    const signs: Record<string, string> = {
        left: '←',
        right: '→',
        up: '↑',
        down: '↓',
        minus: '-',
        equal: '=',
        leftbracket: '[',
        rightbracket: ']',
        backslash: '\\',
        semicolon: ';',
        quote: "'",
        comma: ',',
        period: '.',
        slash: '/',
        grave: '`',
        section: '§',
        pageup: 'PgUp',
        pagedown: 'PgDn',
    };
    if (signs[lower]) return signs[lower];
    const pad = /^keypad(.+)$/.exec(lower);
    if (pad) return `Num ${pad[1].length === 1 ? pad[1] : name.slice(6)}`;
    return name.length === 1 ? name.toUpperCase() : name;
}

/** A modifier alone: «правый ⌥», «правый Alt», «fn». */
export function sideLabel(side: SideKey, os: DictationOs): string {
    if (side === 'Fn') return tr.dictation.sideFn;
    const mac = os === 'mac';
    const mark = side === 'AltRight' ? (mac ? '⌥' : 'Alt') : side === 'MetaRight' ? (mac ? '⌘' : pcMark('Super', os)) : mac ? '⌃' : 'Ctrl';
    return tr.dictation.sideRight(mark);
}

/** The same, as a row's title: «Правый ⌥». fn stays as the key says it. */
export function sideTitle(side: SideKey, os: DictationOs): string {
    const label = sideLabel(side, os);
    return side === 'Fn' ? label : label.charAt(0).toUpperCase() + label.slice(1);
}

/** The key as the person knows it: «правый ⌥», «⌥⇧ Пробел», «Ctrl+Shift+Пробел». */
export function dictationKeyLabel(key: string, os: DictationOs): string {
    const parts = keyParts(key);
    if (parts.side) return sideLabel(parts.side, os);
    const name = parts.key ? keyName(parts.key) : '';
    if (os === 'mac') {
        const marks = parts.modifiers.map((modifier) => MAC_MARKS[modifier]).join('');
        return marks ? `${marks} ${name}`.trim() : name;
    }
    return [...parts.modifiers.map((modifier) => pcMark(modifier, os)), name].filter(Boolean).join('+');
}

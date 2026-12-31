// Клавиша «Сказать» (docs/plans/mic-mode.md, решение 11): в окне пульта — то же, что кнопка. По умолчанию на Mac правый
// ⌥, на других ⌥Пробел (владелец, 26.12); другую выбирают в «Настройках» → «Микрофон» — нажатием. Помнится в этом
// браузере: клавиатура у каждого компьютера своя, права тут ни при чём. С ухом приложения её помнит шлюз
// (`followAppKey`).
//
// A modifier alone types letters with other keys, so its press means nothing until it is held a moment or let go with
// no other key (`lonePress`, the same as crates/duowave-dictation/src/talk.rs does for every program).

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { LONE_MARKS, type TalkKey, functionKey, isLone, keyFromName, loneKey, othersHeld, same, usualTalkKey } from './talk-key-model';
import { keyboardOs, macKeyboard } from '../device-word';

export * from './talk-key-model';

const STORE = 'panel-talk-key';

export const DEFAULT_TALK_KEY: TalkKey = usualTalkKey(macKeyboard());

/** Клавиши, которые сами по себе — не клавиша «Сказать»: модификаторы и то, чем правят текст и уходят из окна. */
const NEVER = new Set([
    'AltLeft',
    'AltRight',
    'ControlLeft',
    'ControlRight',
    'MetaLeft',
    'MetaRight',
    'ShiftLeft',
    'ShiftRight',
    'CapsLock',
    'Escape',
    'Tab',
    'Enter',
    'NumpadEnter',
    'Backspace',
    'Delete',
    'Fn',
]);

function valid(key: unknown): key is TalkKey {
    if (!key || typeof key !== 'object') return false;
    const one = key as Record<string, unknown>;
    return typeof one.code === 'string' && ['alt', 'ctrl', 'meta', 'shift'].every((name) => typeof one[name] === 'boolean');
}

let current: TalkKey = (() => {
    try {
        const stored = JSON.parse(localStorage.getItem(STORE) ?? 'null');
        return valid(stored) ? stored : DEFAULT_TALK_KEY;
    } catch {
        return DEFAULT_TALK_KEY;
    }
})();

const listeners = new Set<(key: TalkKey) => void>();

export function talkKey(): TalkKey {
    return current;
}

export function setTalkKey(next: TalkKey): void {
    current = next;
    try {
        if (same(next, DEFAULT_TALK_KEY)) localStorage.removeItem(STORE);
        else localStorage.setItem(STORE, JSON.stringify(next));
    } catch {
        // приватное окно: помним до перезагрузки
    }
    for (const listener of [...listeners]) listener(next);
}

/** Клавиша «Сказать» для отрисовки: перерисовывает, когда её поменяли. */
export function useTalkKeyChoice(): TalkKey {
    const [value, setValue] = useState(current);
    useEffect(() => {
        setValue(current);
        listeners.add(setValue);
        return () => {
            listeners.delete(setValue);
        };
    }, []);
    return value;
}

/** Пока клавишу выбирают в «Настройках», прежняя не слушает: нажатие — это выбор, а не «Сказать». */
let choosing = false;

export function choosingTalkKey(): boolean {
    return choosing;
}

export function setChoosingTalkKey(on: boolean): void {
    choosing = on;
}

/** Нажата ли клавиша «Сказать». A modifier's own press says it is down itself (`altKey` of the right ⌥). */
export function isTalkKey(event: KeyboardEvent, key: TalkKey = current): boolean {
    if (isLone(key)) return !event.repeat && event.code === key.code && !othersHeld(event);
    return (
        !event.repeat &&
        event.code === key.code &&
        event.altKey === key.alt &&
        event.ctrlKey === key.ctrl &&
        event.metaKey === key.meta &&
        event.shiftKey === key.shift
    );
}

/**
 * Нажатие как клавиша «Сказать» — или почему не годится. Без модификатора годятся только F1…F24: иначе клавиша
 * съела бы букву или пробел в поле ввода. ⌘K и Ctrl+K — поиск пульта.
 */
export function keyOf(event: KeyboardEvent): TalkKey | { problem: string } | null {
    if (NEVER.has(event.code) || !event.code) return null;
    const key: TalkKey = { code: event.code, alt: event.altKey, ctrl: event.ctrlKey, meta: event.metaKey, shift: event.shiftKey };
    const modified = key.alt || key.ctrl || key.meta;
    if (!modified && !functionKey(key.code)) return { problem: tr.voiceInput.keyNeedsModifier };
    if ((key.meta || key.ctrl) && !key.alt && !key.shift && key.code === 'KeyK') return { problem: tr.voiceInput.keyIsSearch };
    return key;
}

/**
 * Waits for the press of a new talk key: a combination, F1–F24, or on a Mac a right modifier let go with nothing else.
 * Escape cancels. Returns what stops the waiting.
 */
export function recordTalkKey(on: { picked: (key: TalkKey) => void; problem: (text: string) => void; cancel: () => void }): () => void {
    let alone: string | null = null;
    const quiet = (event: KeyboardEvent): void => {
        event.preventDefault();
        event.stopPropagation();
    };
    const onDown = (event: KeyboardEvent): void => {
        quiet(event);
        if (event.repeat) return;
        if (event.code === 'Escape') return on.cancel();
        alone = macKeyboard() && event.code in LONE_MARKS && !othersHeld(event) ? event.code : null;
        const next = keyOf(event);
        if (!next) return;
        if ('problem' in next) on.problem(next.problem);
        else on.picked(next);
    };
    const onUp = (event: KeyboardEvent): void => {
        quiet(event);
        if (alone && event.code === alone) on.picked(loneKey(alone));
        alone = null;
    };
    setChoosingTalkKey(true);
    window.addEventListener('keydown', onDown, true);
    window.addEventListener('keyup', onUp, true);
    return () => {
        window.removeEventListener('keydown', onDown, true);
        window.removeEventListener('keyup', onUp, true);
        setChoosingTalkKey(false);
    };
}

/** A line that begins with a key's name («правый ⌥ уже у разговора»), with its capital letter. */
export const sentence = (text: string): string => text.charAt(0).toLocaleUpperCase() + text.slice(1);

/** The key as it is written on the keyboard in front of the person: «⌥ Пробел» on a Mac, «Alt+Пробел» elsewhere, «F5». */
export function keyLabel(key: TalkKey): string {
    if (isLone(key)) return tr.dictation.sideRight(macKeyboard() ? LONE_MARKS[key.code] : PC_LONE[key.code]);
    if (!macKeyboard()) {
        const meta = keyboardOs() === 'windows' ? 'Win' : 'Super';
        return [key.ctrl && 'Ctrl', key.alt && 'Alt', key.shift && 'Shift', key.meta && meta, codeName(key.code)].filter(Boolean).join('+');
    }
    const marks = `${key.ctrl ? '⌃' : ''}${key.alt ? '⌥' : ''}${key.shift ? '⇧' : ''}${key.meta ? '⌘' : ''}`;
    // The boards write «⌥ Пробел»: the marks, a space, the key.
    return marks ? `${marks} ${codeName(key.code)}` : codeName(key.code);
}

const PC_LONE: Record<string, string> = { AltRight: 'Alt', MetaRight: 'Win', ControlRight: 'Ctrl' };

function codeName(code: string): string {
    if (code === 'Space') return tr.voiceInput.keySpace;
    if (code.startsWith('Key')) return code.slice(3);
    if (code.startsWith('Digit')) return code.slice(5);
    if (code.startsWith('Numpad')) return `Num ${code.slice(6)}`;
    const arrows: Record<string, string> = { ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→' };
    const signs: Record<string, string> = {
        Backquote: '`',
        Minus: '-',
        Equal: '=',
        BracketLeft: '[',
        BracketRight: ']',
        Backslash: '\\',
        Semicolon: ';',
        Quote: "'",
        Comma: ',',
        Period: '.',
        Slash: '/',
        IntlBackslash: '§',
    };
    return arrows[code] ?? signs[code] ?? code;
}

/** The key the app listens to on this computer is the panel's too: the gateway keeps it (`GET /api/v1/talk/voice`). */
export function followAppKey(name: string): void {
    const key = keyFromName(name);
    if (key && !same(key, current)) setTalkKey(key);
}

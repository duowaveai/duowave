// Фразы у кнопок (docs/plans/voice-creation.md, принцип 2: «что на кнопках — то и говорите»): видимая кнопка называет
// свои фразы, пока она на экране, — подпись и есть фраза, скрытых команд нет. Услышанное пульт сначала сверяет с фразами
// на экране; не нашлось — это просьба «сделай…» или «Не понятно». Одобрение («Одобрить и поставить») и поле ключа
// фраз не называют: «да» — рукой, личное — только руками. Пока поле личного открыто, микрофон выключен (`hold`).

import { useEffect, useRef, useState } from 'preact/hooks';

import { addAction, dropAction } from './actions';

// The registry itself is DOM-free in actions.ts (checked by scripts/panel-check.ts).
export { matchAction, plain, runAction, screenActions, visiblePhrases } from './actions';

let next = 0;

/**
 * Кнопка называет свои фразы, пока она на экране: услышали фразу (или фразу и слова после неё — `rest`) — `run`, с той
 * фразой, что узнали. Фраза с «~» в начале — основа слова: «~показыв» узнаёт «показывай три» и «показывать 3».
 * Пустой список — кнопка голосу недоступна.
 *
 * While on screen the button has its own id (actions.ts): by it the gateway's «Чутьё» may pick the button for a phrase
 * no phrase on screen took.
 */
export function useVoiceAction(words: string[], run: (rest: string, phrase: string) => void, hint = true): void {
    const latest = useRef(run);
    latest.current = run;
    const key = words.join('|');
    useEffect(() => {
        if (!words.length) return;
        const id = addAction(words, (rest, phrase) => latest.current(rest, phrase), hint);
        return () => dropAction(id);
    }, [key]);
}

// Микрофон выключен, пока открыто поле личного: держат его поля, каждое своё.
const holds = new Set<number>();
const holdListeners = new Set<(held: boolean) => void>();

/** Микрофон выключен сейчас: открыто поле личного. */
export function micHeld(): boolean {
    return holds.size > 0;
}

function tellHold(): void {
    for (const listener of [...holdListeners]) listener(micHeld());
}

/** Поле личного открыто (`on`): пока так, пульт не слушает, и это видно в окне и в доке. */
export function useMicHold(on: boolean): void {
    useEffect(() => {
        if (!on) return;
        const id = (next += 1);
        holds.add(id);
        tellHold();
        return () => {
            holds.delete(id);
            tellHold();
        };
    }, [on]);
}

/** Выключен ли микрофон сейчас — для дока и полосы. */
export function useMicHeld(): boolean {
    const [held, setHeld] = useState(micHeld);
    useEffect(() => {
        holdListeners.add(setHeld);
        return () => {
            holdListeners.delete(setHeld);
        };
    }, []);
    return held;
}

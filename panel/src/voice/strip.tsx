// Полоса голоса над доком (docs/plans/voice-creation.md, «Голос пульта»; макет docs/design/voice-creation, шаги «Сказали»,
// «Готово», «На столе»): кто сейчас говорит и что сказано. Пульт слушает — уровень, потом слова крупно и где их
// слышали (облако — янтарём); агент взял работу — его слова и где он (облако — янтарь, дома — своё); готово — строка
// шлюза, отсчёт слушания и подсказки «Можно сказать»; поле ключа открыто — микрофон выключен. Подсказки — кнопки:
// что на них, то и говорят (phrases.ts).

import { useEffect, useState } from 'preact/hooks';

import { useWorksShown } from '../chat/state';
import { tr } from '../i18n';
import { Pill, type PillFace, type PillRow, type PillView } from './pill';

/** Чей цвет у метки: своё и дома — лайм, снаружи — янтарь, агент — фиолет. */
export type Tone = 'own' | 'out' | 'agent';

export interface StripChip {
    label: string;
    /** Что делает подсказка; без него — слова для голоса, нажатием не делается ничего. */
    act?: () => void;
}

export interface StripMessage {
    /**
     * listen — пульт слушает; agent — агент взял работу; ready — готово, ждём ответа; done — сделано; hold — микрофон
     * выключен; note — просто слова; answer — ответ «Мозга» в режиме «Микрофон»: вопрос крупно, ответ растёт по фразам.
     */
    kind: 'listen' | 'agent' | 'ready' | 'done' | 'hold' | 'note' | 'answer';
    head: string;
    /** Метка справа: где слышали, где агент, сколько ещё слушаю. */
    chip?: { text: string; tone: Tone };
    /** Слова крупно — что сказал человек. */
    caps?: string;
    /** Строка — что отвечают. */
    text?: string;
    chips?: StripChip[];
    /** Мелкая строка под подсказками. */
    after?: string;
    /** Уровень микрофона 0…1, пока слушаем. */
    level?: number;
    /** Ждём ответа столько секунд (кольцо у микрофона). */
    wait?: number;
    /**
     * Работа, о которой полоса спрашивает (voice/flow.tsx): ответ на неё любым путём — голосом, кнопкой, с другого
     * устройства — снимает вопрос с полосы (замечание 5 теста 19.11).
     */
    work?: string;
    /**
     * The same words stand in the chat as a line or a card: the answer of the conversation, the result of a work. The
     * open chat or project does not show them a second time over itself (owner 05.12).
     */
    inChat?: boolean;
}

type Listener = (message: StripMessage | null) => void;

// «Текстом колонке…» (решение 1): прежнее «Сказать через колонку» — лист с текстом, который колонка произнесёт; его
// открывает пульт (app.tsx), а просят о нём поиск и полоса.
const sayListeners = new Set<() => void>();

/** Открыть «Текстом колонке…». */
export function requestTextToStation(): void {
    for (const listener of [...sayListeners]) listener();
}

/** Кто открывает «Текстом колонке…» (пульт). Возвращает, как перестать. */
export function onTextToStation(listener: () => void): () => void {
    sayListeners.add(listener);
    return () => sayListeners.delete(listener);
}

let current: StripMessage | null = null;
let hideAt = 0;
let timer = 0;
const listeners = new Set<Listener>();

function tell(): void {
    for (const listener of [...listeners]) listener(current);
}

/** Показать полосу; `ms` — сколько держать (0 — пока не сменят). */
export function showStrip(message: StripMessage, ms = 0): void {
    window.clearTimeout(timer);
    current = message;
    hideAt = ms ? Date.now() + ms : 0;
    if (ms) timer = window.setTimeout(() => hideStrip(), ms);
    tell();
}

/**
 * Поправить то, что на полосе сейчас (уровень микрофона, отсчёт, новая фраза ответа), если на ней это же. `ms` —
 * сколько ещё держать с этой минуты; без него срок прежний.
 */
export function updateStrip(kind: StripMessage['kind'], patch: Partial<StripMessage>, ms?: number): void {
    if (!current || current.kind !== kind) return;
    current = { ...current, ...patch };
    if (ms !== undefined) {
        window.clearTimeout(timer);
        hideAt = ms ? Date.now() + ms : 0;
        if (ms) timer = window.setTimeout(() => hideStrip(), ms);
    }
    tell();
}

// «×» на полосе — рука человека: кто говорит ответ (voice/speak.ts), обрывает и голос. Полоса, ушедшая по времени,
// никого не обрывает.
const closeListeners = new Set<() => void>();

/** Кому сказать, что полосу закрыли рукой. Возвращает, как перестать. */
export function onStripClosed(listener: () => void): () => void {
    closeListeners.add(listener);
    return () => closeListeners.delete(listener);
}

/** «×»: закрыть полосу и оборвать то, что за ней стоит. */
export function closeStrip(): void {
    for (const listener of [...closeListeners]) listener();
    hideStrip();
}

export function hideStrip(): void {
    window.clearTimeout(timer);
    current = null;
    hideAt = 0;
    tell();
}

/** Что на полосе сейчас. */
export function stripNow(): StripMessage | null {
    return hideAt && Date.now() > hideAt ? null : current;
}

/** Every change of the strip (voice/call.ts takes the words of the talk from it). */
export function onStrip(listener: Listener): () => void {
    listeners.add(listener);
    return () => void listeners.delete(listener);
}

export function useStrip(): StripMessage | null {
    const [message, setMessage] = useState<StripMessage | null>(stripNow);
    useEffect(() => {
        listeners.add(setMessage);
        return () => {
            listeners.delete(setMessage);
        };
    }, []);
    return message;
}

/** Неудачи, у которых ДиВи огорчён. */
const SAD_HEADS = (): string[] => [
    tr.voice.failedHead,
    tr.voice.failedTry,
    tr.voice.notRecognized,
    tr.voice.notCaught,
    tr.voice.notHeard,
    tr.voice.micFailed,
    tr.voice.noMic,
    tr.voice.notUnderstood,
];

/**
 * Сообщение полосы как пилюля над доком (docs/plans/voice-pill.md): тот же остров, что у выреза экрана, — ДиВи в
 * настроении шага, слова, ответ, кнопки ответа на вопрос работы и подсказки «Можно сказать».
 */
export function pillOf(message: StripMessage): PillView {
    const rows: PillRow[] = [];
    const buttons = (message.chips ?? []).filter((chip) => chip.act).map((chip) => ({ label: chip.label, tone: 'dark' as const, act: chip.act }));
    const say = (message.chips ?? []).filter((chip) => !chip.act).map((chip) => chip.label);
    let face: PillFace = 'idle';
    const view: PillView = { rows, close: closeStrip, note: message.chip?.text };
    switch (message.kind) {
        case 'listen':
            face = 'listen';
            view.level = message.level ?? 0;
            view.note = message.head;
            if (message.caps) rows.push({ t: 'words', text: message.caps });
            if (message.text) rows.push({ t: 'sub', text: message.text });
            break;
        case 'answer':
            if (message.wait) {
                face = 'listen';
                view.ring = message.wait;
            } else if (!message.text) {
                face = 'think';
                view.dots = true;
            } else if (message.head === tr.voice.answering) {
                face = 'speak';
                view.wave = true;
            } else {
                face = 'success';
            }
            if (message.wait || !message.text) view.note = message.head;
            if (message.caps) rows.push({ t: 'you', text: message.caps });
            if (message.text) rows.push({ t: 'text', text: message.text });
            break;
        case 'agent':
            face = 'think';
            view.dots = true;
            rows.push({ t: 'title', text: message.head });
            if (message.text) rows.push({ t: 'sub', text: message.text });
            break;
        case 'ready':
            face = 'surprise';
            if (message.wait) view.ring = message.wait;
            rows.push({ t: 'title', text: message.head });
            if (message.text) rows.push({ t: 'text', text: message.text });
            break;
        case 'done':
            face = 'success';
            view.check = message.head;
            if (message.caps) rows.push({ t: 'you', text: message.caps });
            if (message.text) rows.push({ t: 'text', text: message.text });
            break;
        case 'hold':
            view.alert = true;
            rows.push({ t: 'title', text: message.head });
            if (message.text) rows.push({ t: 'sub', text: message.text });
            break;
        case 'note':
            if (SAD_HEADS().includes(message.head)) face = 'sad';
            rows.push({ t: 'title', text: message.head });
            if (message.caps) rows.push({ t: 'you', text: message.caps });
            if (message.text) rows.push({ t: 'sub', text: message.text });
            break;
    }
    if (buttons.length) rows.push({ t: 'buttons', items: buttons });
    if (say.length) rows.push({ t: 'say', label: tr.voice.canSay, items: say });
    if (message.after) rows.push({ t: 'sub', text: message.after });
    view.face = face;
    return view;
}

/** What is heard and answered stands with DiVi, in a call or as one phrase (voice/phrase.ts), never on the pill (the
 * owner, 22.12: «чёрную полосу уберём»). */
const TALK: ReadonlyArray<StripMessage['kind']> = ['listen', 'answer'];
/** While she stands there, her panel tells these too. */
const CALLS: ReadonlyArray<StripMessage['kind']> = ['hold', 'note'];

/** Полоса над доком: пилюля. Пусто — её нет. */
export function VoiceStrip({ chatOpen = false, calling = false }: { chatOpen?: boolean; calling?: boolean }) {
    const message = useStrip();
    const shown = useWorksShown();
    if (!message || TALK.includes(message.kind)) return null;
    // While a call goes on (and until the ear says it is over), its panel tells what went wrong too (owner, 22.12: the
    // pill lay over the call's line, and its «×» closed the pill, not the call).
    if (calling && CALLS.includes(message.kind)) return null;
    // A question about a work whose card the open conversation shows with its buttons is asked there, not over it.
    if (message.work && shown(message.work)) return null;
    // The chat already shows these words. The pill still comes while the microphone waits for an answer (`wait`).
    if (chatOpen && message.inChat && !message.wait) return null;
    return <Pill view={pillOf(message)} place="dock" />;
}

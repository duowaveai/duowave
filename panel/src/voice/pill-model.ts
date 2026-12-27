// Что показывает пилюля полосы поверх окон и сколько (docs/plans/voice-pill.md), без DOM и без слов: слова кладёт
// страница (screens/voice-strip.tsx). Проверяет panel-check.
//
// Порядок: разговор с ухом, потом звенящий таймер компьютера (до «Стоп»), потом только что прозвучавший ответ
// (дочитать), потом сбой уха, потом отложенная мысль (она часть разговора), потом остров «готов слушать» (нажали на
// линию), потом вопрос работы (2 минуты в острове, потом огонёк на линии), потом готовая работа (15 секунд). Остальное
// время — линия; пока идёт таймер компьютера, на ней его отсчёт. Мышь на пилюле держит её, но не дольше HOVER_HOLD_MS
// сверх срока (28.11, владелец: ответ остался и не убирался — окно без фокуса не узнаёт, что мышь ушла).

import type { AppVoiceState, ClientCardView, RequestStep, RequestView, TimerView } from '../api';

/** Вопрос работы держит остров столько, потом сворачивается в точку у выреза. */
export const ASK_FOR_MS = 120_000;
/** Готовая работа держит остров столько. */
export const DONE_FOR_MS = 15_000;
/** Работа, кончившаяся раньше, на остров уже не выходит (окно открыли позже). */
export const DONE_FRESH_MS = 60_000;
/** Сбой уха держит остров столько. */
export const PROBLEM_FOR_MS = 10_000;
/** Остров «готов слушать» после нажатия на линию держится столько. */
export const READY_FOR_MS = 8_000;
/** Мышь на пилюле держит её не дольше этого сверх её срока: потом остров всё равно сворачивается в линию. */
export const HOVER_HOLD_MS = 30_000;

/** Сколько держать прозвучавший ответ, чтобы его дочитать: около 15 знаков в секунду, от 4 до 12 секунд. */
export function readMs(text: string): number {
    return Math.min(12_000, Math.max(4_000, Math.round((text.length / 15) * 1000)));
}

/** Ответ по частям для подчёркивания: сказанное, звучащее сейчас, ещё не сказанное. */
export function splitAnswer(answer: string, saying?: string): { said: string; now: string; next: string } {
    const text = answer.trim();
    const now = saying?.trim() ?? '';
    if (!now) return { said: text, now: '', next: '' };
    if (!text) return { said: '', now, next: '' };
    const at = text.indexOf(now);
    if (at < 0) return { said: text, now: '', next: '' };
    return { said: text.slice(0, at), now, next: text.slice(at + now.length) };
}

/**
 * Где думал ИИ этого вопроса и какой инструмент работает сейчас: по шагам запроса журнала. The tool is the journal's
 * open tool step, by its name for people (its `what`; none — a plain «Смотрю…»), never an app's id (the hand check of
 * 11.12, finding 20).
 */
export function thinkPlace(steps: RequestStep[] | undefined): { out: boolean; model?: string; tool?: { name?: string } } | null {
    const all = steps ?? [];
    const think = [...all].reverse().find((step) => step.phase === 'think');
    if (!think) return null;
    const last = all[all.length - 1];
    const tool = last && last.phase === 'tool' && last.ms === undefined ? { name: last.what || undefined } : undefined;
    return { out: think.by === 'cloud', model: think.what || undefined, tool };
}

/**
 * Верх экрана в точках: вырез (ширина и высота, без выреза — нули) и строка меню (её высота, 0 — не знаем или она
 * прячется). Приложение передаёт их в адресе окна полосы.
 */
export interface Notch {
    width: number;
    height: number;
    bar?: number;
}

/**
 * Капсула в покое (28.11, владелец): чёрная, висит отдельно, в воздухе. Без выреза — посреди строки меню, не касаясь
 * края экрана. Внутри живой знак DuoWave. Вечером того же дня владелец попросил её побольше, как капсулы Vorssaint, и
 * чтобы под мышью она чуть подрастала и показывала клавишу, а по нажатию раскрывалась.
 *
 * 04.12, the owner: at a notch it hung under the menu bar and covered the tabs. Now it rests there as Vorssaint's island
 * does: the notch itself, a little wider. It hangs from the top edge, as tall as the notch, with a wing on each side of
 * the camera: DuoWave's mark on the left, the waiting light or the talk key on the right. Nothing goes below the menu
 * bar. On a screen without a notch it floats in the middle of the menu bar and stays inside it.
 */
/** Под мышью — на 10 точек с каждой стороны и на 5 выше, как у Vorssaint (без выреза — не выше строки меню). */
export const LINE = { width: 120, height: 26, gap: 4, waiting: 14, hover: { width: 140, height: 31 }, bar: 24 };
/** The wings beside the camera: 44 points each at rest, as Vorssaint's; under the mouse they grow to hold the talk key. */
export const WING = { rest: 44, hover: 56, pad: 12 };

/** The talk key's width in the pill's 12 px type, guessed by its letters («⌥ Пробел» about 55). */
export function keyWidth(hint?: string): number {
    if (!hint) return 0;
    let width = 0;
    for (const char of hint) width += char === ' ' ? 3.5 : /[⌃⌥⇧⌘]/.test(char) ? 10 : 7.4;
    return Math.ceil(width);
}

/** A timer's time left in the pill's 12 px type, tabular figures: a digit about 7 points, a colon 3.5. */
export function countWidth(count?: string): number {
    if (!count) return 0;
    let width = 0;
    for (const char of count) width += char === ':' ? 3.5 : 7;
    return Math.ceil(width);
}

/**
 * The capsule's box. `count`: a timer's time left that the capsule shows (stage 6 of docs/plans/agent-first-decisions.md):
 * it widens both wings as the key does, and keeps them so under the mouse, so the capsule does not shrink there.
 */
export function lineBox(notch: Notch, waiting: boolean, hovered = false, hint?: string, count?: string): { width: number; height: number; top: number } {
    if (notch.width > 0) {
        // Beside the camera, from the top edge, as tall as the notch. The waiting light takes the right wing and does
        // not widen it. The mouse widens both wings alike, so the camera stays in the middle.
        const wing = Math.max(hovered ? Math.max(WING.hover, keyWidth(hint) + 2 * WING.pad) : WING.rest, count ? countWidth(count) + 2 * WING.pad : 0);
        return { width: Math.round(notch.width) + 2 * wing, height: Math.round(notch.height), top: 0 };
    }
    const base = hovered ? LINE.hover : LINE;
    const width = base.width + (waiting ? LINE.waiting : 0);
    const bar = notch.bar && notch.bar > 0 ? notch.bar : LINE.bar;
    // Посреди строки меню и внутри неё: не ближе 2 точек к её краям.
    const height = Math.min(base.height, Math.max(16, bar - 4));
    return { width, height, top: Math.max(2, Math.round((bar - height) / 2)) };
}

/**
 * Where the window takes the mouse while the pill rests: over the capsule as it is under the mouse, with a margin at the
 * sides, and never below the menu bar (04.12: a margin under the capsule caught the clicks meant for the tabs).
 */
export function lineFit(notch: Notch, waiting: boolean, hint?: string, count?: string): { width: number; height: number } {
    const hovered = lineBox(notch, waiting, true, hint, count);
    const camera = notch.width > 0;
    const side = camera ? Math.ceil(shoulderOf(hovered.height)) + 2 : 12;
    const bar = camera ? Math.round(notch.height) : notch.bar && notch.bar > 0 ? notch.bar : LINE.bar;
    return { width: hovered.width + 2 * side, height: Math.max(bar, hovered.top + hovered.height) };
}

/**
 * The shoulders (04.12, the owner: «скругления у основания»): where the island meets the screen's top edge, its sides
 * curve out into the edge, as Vorssaint draws them: 0.19 of the island's height, at most 14 points.
 */
export const shoulderOf = (height: number): number => Math.min(14, Math.max(0, height) * 0.19);

/**
 * The open island hangs from the screen's top edge on every Mac: at a notch it takes the notch in, and on a screen with
 * none (an external display) it looks the same (the owner, 01.12: «Вплотную к краю»; before, it floated 6 points below
 * the edge, over the menu bar, and looked slid). The capsule at rest still floats in the menu bar (`lineBox`).
 */
export const islandTop = (_notch: Notch): number => 0;

/**
 * Each row's key is its kind and how many of that kind came before it: a row that comes or goes above another does not
 * mount the other again (with the place in the key, «Слушаю» giving way to your words re-ran every row's entrance).
 */
export function rowKeys<Row extends { t: string }>(rows: Row[]): Array<[string, Row]> {
    const seen: Record<string, number> = {};
    return rows.map((row) => {
        const count = seen[row.t] ?? 0;
        seen[row.t] = count + 1;
        return [`${row.t}-${count}`, row];
    });
}

/** A timer's time left as the pill shows it: «0:42», «2:59», «12:05», from an hour «1:05:00». */
export function timerClock(seconds: number): string {
    const s = Math.max(0, Math.ceil(seconds));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const two = (n: number) => String(n).padStart(2, '0');
    return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

/**
 * What the capsule counts down: the computer's timer going that rings first (none paused, none ringing), its time left
 * at `now` (the gateway's clock) — or null, nothing goes.
 */
export function timerCount(timers: TimerView[] | undefined, now: number): string | null {
    const going = (timers ?? []).filter((timer) => !timer.paused && !timer.ringing && timer.endsAt > now);
    if (!going.length) return null;
    const soonest = going.reduce((first, timer) => (timer.endsAt < first.endsAt ? timer : first));
    return timerClock((soonest.endsAt - now) / 1000);
}

/** Сколько минут назад: 0 — только что. */
export const minutesAgo = (at: number, now: number): number => Math.max(0, Math.floor((now - at) / 60_000));

/** Что сейчас у пилюли: выбор страницы полосы. */
export type StripShown =
    | { kind: 'voice' }
    /** A timer of the computer rings: the island shows it with «Стоп» until it stops. */
    | { kind: 'ringing' }
    | { kind: 'answered' }
    | { kind: 'problem' }
    | { kind: 'parked' }
    | { kind: 'question'; id: string; more: number }
    | { kind: 'ready' }
    | { kind: 'result'; id: string; more: number }
    /** Линия: ничего не идёт; `waiting` — вопрос работы, свёрнутый в огонёк на её конце. */
    | { kind: 'line'; waiting?: string };

export interface StripInput {
    now: number;
    voice: AppVoiceState;
    /** Ответ ещё дочитывают до этого времени (0 — нет). */
    answeredUntil: number;
    /** Сбой уха показан до этого времени (0 — нет). */
    problemUntil: number;
    /** Остров «готов слушать» до этого времени (0 — нет). */
    readyUntil: number;
    parked: boolean;
    /** Вопросы работ, что ждут ответа: когда страница их впервые увидела, свёрнуты ли в точку. */
    questions: Array<{ id: string; seenAt: number; dotted: boolean }>;
    /** Готовые работы: когда кончились и когда страница их увидела. */
    results: Array<{ id: string; updatedAt: number; seenAt: number }>;
    /** Мышь на пилюле: часы стоят. */
    hover: boolean;
    /** Какой по счёту из дел показать (кружок «ещё»). */
    index: number;
    /**
     * «Говорить» was pressed on the island and the ear has not answered yet: the island shows the talk at once instead
     * of folding into the capsule and opening again when the ear says it listens (01.12, the owner: it flickered).
     */
    pressed?: boolean;
    /**
     * A click beside the island (or Escape) while the computer thought or spoke: the island folds into the line and the
     * talk goes on; its answer opens the island again (owner 04.12: before, the click stopped the talk and its answer
     * never came).
     */
    folded?: boolean;
    /**
     * A timer the gateway keeps on the computer rings (stage 6 of docs/plans/agent-first-decisions.md): it comes right
     * after the talk — a «стоп» said to the computer is a talk — and stays until it is stopped or rings out.
     */
    ringing?: boolean;
}

export function stripShown(input: StripInput): StripShown {
    const { now, hover } = input;
    // До срока — всегда; после — пока мышь на пилюле, но не дольше HOVER_HOLD_MS.
    const holds = (until: number): boolean => until > now || (hover && until > 0 && now - until < HOVER_HOLD_MS);
    if ((input.voice !== 'quiet' || input.pressed) && !input.folded) return { kind: 'voice' };
    if (input.ringing) return { kind: 'ringing' };
    if (holds(input.answeredUntil)) return { kind: 'answered' };
    if (holds(input.problemUntil)) return { kind: 'problem' };
    if (input.parked) return { kind: 'parked' };
    if (holds(input.readyUntil)) return { kind: 'ready' };
    const open = input.questions.filter((question) => !question.dotted && holds(question.seenAt + ASK_FOR_MS));
    const results = input.results.filter((result) => now - result.updatedAt < DONE_FRESH_MS && holds(result.seenAt + DONE_FOR_MS));
    // Решение важнее итога: вопросы первыми, потом итоги.
    const items = [
        ...open.map((question) => ({ kind: 'question' as const, id: question.id })),
        ...results.map((result) => ({ kind: 'result' as const, id: result.id })),
    ];
    if (items.length) {
        const item = items[((input.index % items.length) + items.length) % items.length];
        return { ...item, more: items.length - 1 };
    }
    const waiting = input.questions[0];
    return waiting ? { kind: 'line', waiting: waiting.id } : { kind: 'line' };
}

/** Кнопки карточки работы для пилюли: подпись, нажатие, главная ли (лайм — «да» вопроса). */
export interface CardButton {
    label: string;
    tap: string;
    with: unknown;
    main: boolean;
    /** A yes that has to be read first: the question it allows must stand beside it. */
    read?: boolean;
}

/** The dangerous question a card asks, by its id: its yes has to be read first. Null: it asks none. */
export function askedOf(card: ClientCardView['card']): string | null {
    const raw = (card.buttons as Array<{ with?: { q?: unknown }; read?: boolean }> | undefined) ?? [];
    const q = raw.find((button) => button.read)?.with?.q;
    return typeof q === 'string' ? q : null;
}

/**
 * The question a yes said now would answer (docs/plans/dangerous-yes.md, «When it counts»): the newest dangerous one the
 * island showed and nobody folded. It stays on the island while the computer listens, so it is seen as it is answered.
 */
export function askedAloud(cards: ClientCardView[], seenAt: (id: string) => number, dotted: (id: string) => boolean, now: number): ClientCardView | null {
    const open = cards.filter((card) => askedOf(card.card) && !dotted(card.id) && now - seenAt(card.id) < ASK_FOR_MS);
    return open.reduce<ClientCardView | null>((last, card) => (last && seenAt(last.id) >= seenAt(card.id) ? last : card), null);
}

/**
 * Варианты выбора и кнопки карточки ленты «Сейчас» (crates/duowave-apps/src/client): не больше трёх вариантов. Кнопка
 * рядом с выбором («Не сейчас») его не решает и стоит последней, как в чате (cards/answers.tsx).
 */
export function cardButtons(card: ClientCardView['card']): { buttons: CardButton[]; moreChoices: boolean; free: boolean } {
    const raw = (card.buttons as Array<{ text: string; tap: string; with?: unknown; read?: boolean }> | undefined) ?? [];
    const own: CardButton[] = raw.slice(0, 4).map((button) => ({
        label: button.text,
        tap: button.tap,
        with: button.with ?? {},
        main: button.tap === 'answer' && (button.with as { answer?: string } | undefined)?.answer === 'yes',
        ...(button.read ? { read: true } : {}),
    }));
    const choice = card.choice as { options: Array<{ id: string; text: string }>; tap: string } | undefined;
    const options = choice?.options ?? [];
    const offered = options.slice(0, 3).map((option) => ({ label: option.text, tap: choice!.tap, with: { id: option.id }, main: false }));
    return { buttons: [...offered, ...own], moreChoices: options.length > 3, free: !!card.input };
}

/** The device of the computer's own ear in the journal (the gateway's `core::origin::COMPUTER`). */
const COMPUTER_EAR = 'computer';

/** The device of a talk through a phone begins so (the gateway's `core::origin::PHONE_PREFIX`). */
const PHONE_EAR = 'phone:';

/** How a speaker's question goes, as the island shows it while the computer's own ear is quiet. */
export interface SpeakerTurn {
    phase: 'listen' | 'think' | 'speak' | 'answered';
    /** The words heard so far. */
    you: string;
    answer: string;
    /** Said into a phone (docs/plans/phone-ear.md, stage 2), not to a speaker: the island says «телефон». */
    phone: boolean;
}

/**
 * The speaker's question to show on the island (owner's hand check 01.12: «говоришь, и там сразу видно, что что-то
 * диктуется»): the newest voice question of a speaker of the home, going now, or ended with an answer not yet read.
 * Shown only by the setting «Показывать, что слышит колонка» (off by default) and only while the computer's own ear is
 * quiet. `requests` come newest first, as the live feed keeps them.
 */
export function speakerTurn(requests: RequestView[], now: number): SpeakerTurn | null {
    const trip = requests.find((request) => request.kind === 'voice' && request.device !== COMPUTER_EAR && !request.parent);
    if (!trip) return null;
    const you = (trip.text ?? trip.partial ?? '').trim();
    const answer = (trip.answer ?? '').trim();
    const phone = trip.device.startsWith(PHONE_EAR);
    if (trip.status === 'active') {
        const phase = trip.phase === 'think' || trip.phase === 'tool' ? 'think' : trip.phase === 'speak' || trip.phase === 'play' ? 'speak' : 'listen';
        return { phase, you, answer, phone };
    }
    const started = Date.parse(trip.startedAt);
    if (!answer || !Number.isFinite(started)) return null;
    const ended = started + (trip.ms ?? 0);
    return now < ended + readMs(answer) ? { phase: 'answered', you, answer, phone } : null;
}

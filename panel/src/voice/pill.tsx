// Пилюля голоса (docs/plans/voice-pill.md): остров у выреза экрана в окне поверх других окон (screens/voice-strip.tsx)
// и та же пилюля над доком в окне DuoWave (voice/strip.tsx). Слева тот, кто говорит: живой знак DuoWave (ДиВи логотипа,
// @duowave/mascot/mark) или знак агента. Справа то, что идёт сейчас: уровень звука, точки «думаю», волна голоса,
// галочка «готово». Ниже строки: ваши слова, ответ с подчёркнутой звучащей фразой, вопрос работы с кнопками, сбой с
// кнопкой, которая его чинит. Когда ничего не идёт, остров сворачивается в капсулу с живым знаком.
// Сама пилюля ничего не знает о шлюзе: что показать, ей говорит `PillView`.
//
// 28.11, владелец: 3D-ДиВи в пилюле смотрелся плохо, нужен простой живой логотип; ответ уходил за край (строки были
// внутри <button>, а WebKit не переносит в нём текст); свёрнутый остров должен оставаться тонкой линией всегда.

import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { type DiviMark, type DiviState, mountDivi } from '@duowave/mascot/mark';

import { LookFace } from '../face/look-face';
import { useFaceAvatar, useFaceLook } from '../face/state';
import { language, tr } from '../i18n';
import { KCloud, KHome } from '../kit/icons';
import { useMediaUrl } from '../ui/media';
import { type Notch, islandTop, lineBox, rowKeys, shoulderOf } from './pill-model';
import { ISLAND_SPRINGS, POP, type Spring, SpringValue, springKeyframes } from './spring';
import { ScreenOrb } from '../kit/screen-orb';
import { SCREEN_NAME } from './touch';
import '../ui/pill.css';

export type { Notch } from './pill-model';

/** Что делает знак слева: слушает, думает, говорит, рад, грустит, удивлён вопросом, ждёт (отложенная мысль). */
export type PillFace = 'idle' | 'listen' | 'think' | 'speak' | 'success' | 'sad' | 'surprise' | 'tender';

/** Состояние живого знака для каждого вида пилюли (mascot/src/characters/deevi/mark.ts). */
const MARK_STATE: Record<PillFace, DiviState> = {
    idle: 'idle',
    listen: 'listen',
    think: 'think',
    speak: 'speak',
    success: 'happy',
    sad: 'sad',
    surprise: 'listen',
    tender: 'wink',
};

export interface PillButton {
    label: string;
    /** lime — главное действие (одно на пилюлю), dark — остальные, stop — «Стоп» с квадратиком, screen — синяя ScreenWave. */
    tone?: 'lime' | 'dark' | 'stop' | 'screen';
    act?: () => void;
    disabled?: boolean;
}

export type PillRow =
    /** Подсказка мелко по центру. */
    | { t: 'hint'; text: string }
    /** Ваши слова мелко, одной строкой; буквы языка слуха впереди. */
    | { t: 'you'; text: string; language?: string }
    /** Слова, пока вы говорите: крупнее, с курсором. */
    | { t: 'words'; text: string; language?: string }
    | { t: 'title'; text: string }
    | { t: 'text'; text: string }
    | { t: 'sub'; text: string }
    /** Ответ: сказанное, звучащее сейчас (подчёркнуто), ещё не сказанное (бледнее). */
    | { t: 'answer'; said: string; now: string; next: string }
    | { t: 'code'; text: string }
    | { t: 'buttons'; items: PillButton[]; note?: string }
    /** «Можно сказать»: фразы-подсказки, не кнопки. */
    | { t: 'say'; label: string; items: string[] };

export interface PillAgent {
    name: string;
    /** claude — знак Claude, иначе первые буквы имени. */
    mark: 'claude' | 'letters';
}

export interface PillView {
    face?: PillFace;
    /** Знак агента вместо ДиВи: вопрос или итог работы. */
    agent?: PillAgent;
    /** Уровень звука 0…1, пока слушает. */
    level?: number;
    /** Голос звучит: волна справа. */
    wave?: boolean;
    /** Думает: три точки справа. */
    dots?: boolean;
    /**
     * Где думает, значком у точек (выбор владельца 16.12): облако — через интернет (янтарь), дом — на этом компьютере
     * (лайм). Слова — для подсказки и чтения с экрана.
     */
    where?: { out: boolean; label: string };
    /** Окно ответа: кольцо вокруг ДиВи тает за столько секунд. */
    ring?: number;
    /** Клавиша «Сказать», когда пилюля подсказывает её. */
    keycap?: string;
    alert?: boolean;
    /** Галочка и слово: «готово · только что». */
    check?: string;
    /** Мелкий текст справа: «ждёт ответа», «0:04», «шаг 3 из 30». */
    note?: string;
    /** Кружок состояния работы справа (16.12, «Управление экраном»): синий идёт, янтарный ждёт, зелёный готово,
     * красный сбой. */
    status?: 'acting' | 'waiting' | 'paused' | 'held' | 'done' | 'failed';
    /**
     * ScreenWave's own look (docs/plans/screenwave-look.md, decision 2): a blue edge and its mark in place of ДиВи;
     * amber while a «да» waits, grey on a pause, the lime check when done.
     */
    screen?: 'listen' | 'act' | 'wait' | 'pause' | 'done';
    close?: () => void;
    rows: PillRow[];
    /** Нажатие на ДиВи или на текст без кнопок: окно DuoWave. */
    open?: () => void;
    /** Ещё дела рядом кружком: сколько и как перейти к следующему. */
    more?: { count: number; next: () => void };
}

/** Где пилюля: у выреза экрана (окно поверх других) или над доком в окне DuoWave. */
export type PillPlace = 'notch' | 'dock';

/** Ширина острова: свёрнутого — вырез и два «уха», развёрнутого — для текста. */
export const PILL_WIDE = 500;
const EAR = 92;
const COMPACT_LEAST = 240;

export function pillWidth(view: PillView, notch: Notch): number {
    if (view.rows.length > 0) return Math.max(PILL_WIDE, notch.width + 2 * EAR);
    return Math.max(COMPACT_LEAST, notch.width + 2 * EAR);
}

/**
 * Высота верхней строки, как в макете (доска «Chosen»): 34; у выреза — как сам вырез. В ней только знак слева и то,
 * что идёт, справа; у выреза между ними камера. Текст всегда ниже: у выреза — под ним.
 */
export const topOf = (notch: Notch): number => Math.max(34, Math.round(notch.height));

/** Грубая высота до первого замера (окно ещё не показано и не раскладывает страницу): верх и строки. */
export function pillHeightGuess(view: PillView, notch: Notch): number {
    const top = topOf(notch);
    const rows = view.rows;
    if (!rows.length) return top;
    const perRow: Record<PillRow['t'], number> = {
        hint: 18,
        you: 18,
        words: 44,
        title: 44,
        text: 44,
        sub: 36,
        answer: 66,
        code: 26,
        buttons: 32,
        say: 30,
    };
    return top + rows.reduce((sum, row) => sum + perRow[row.t], 0) + 8 * (rows.length - 1) + 18;
}

/** Enter и пробел нажимают то, что сделано не кнопкой (роль button). */
const pressKeys = (act: () => void) => (event: KeyboardEvent) => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    event.preventDefault();
    act();
};

/**
 * A new state lands on its mark with a small pop, as drip lands one (owner 01.12, github.com/jrnxf/drip): the mark
 * stays the same element, a Web Animation scales it from 0.86 on a bouncy spring. Nothing is mounted again.
 */
function pop(node: Element | null) {
    if (!node || quietMotion() || typeof (node as HTMLElement).animate !== 'function') return;
    const { frames, seconds } = springKeyframes(POP.spring, POP.from, 1, (scale) => ({ transform: `scale(${scale})` }));
    (node as HTMLElement).animate(frames, { duration: seconds * 1000, easing: 'linear' });
}

/**
 * Живой знак DuoWave слева: состояние меняется, знак тот же (его анимация не начинается заново). Кольцо окна ответа
 * обнимает его снаружи. Нажатие — окно DuoWave, когда есть `open`. A character with its own picture stands here in
 * DiVi's place (16.12, the owner: «лого персонажа можно и в pill поставить, если стоит не стандартный»). `quiet`: the
 * capsule at rest hides it; the mouse over it, a talk or a work bring it back (16.12).
 */
function Face({ face, ring, open, quiet }: { face: PillFace; ring?: number; open?: () => void; quiet?: boolean }) {
    const look = useFaceLook();
    const picture = useFaceAvatar();
    const avatar = useMediaUrl(look ? null : picture);
    const figure = useRef<HTMLSpanElement>(null);
    const host = useRef<HTMLSpanElement>(null);
    const mark = useRef<DiviMark | null>(null);
    const state = MARK_STATE[face];
    const playing = useRef(state);
    useLayoutEffect(() => {
        if (!host.current) return;
        const made = mountDivi(host.current, { state: playing.current });
        mark.current = made;
        return () => {
            made.destroy();
            mark.current = null;
        };
    }, []);
    useEffect(() => {
        if (state === playing.current) return;
        playing.current = state;
        mark.current?.state(state);
        pop(figure.current ?? host.current);
    }, [state]);
    return (
        <span
            class={`vpill-face${ring ? ' has-ring' : ''}${open ? ' is-link' : ''}${quiet ? ' is-quiet' : ''}`}
            role={open ? 'button' : undefined}
            tabIndex={open ? 0 : undefined}
            aria-label={open ? tr.voice.pillOpen : undefined}
            onClick={open}
            onKeyDown={open ? pressKeys(open) : undefined}
        >
            {ring ? (
                <svg class="vpill-ring" viewBox="0 0 28 28" aria-hidden="true">
                    <circle cx="14" cy="14" r="12.5" class="vpill-ring-track" />
                    <circle cx="14" cy="14" r="12.5" class="vpill-ring-left" style={{ animationDuration: `${ring}s` }} />
                </svg>
            ) : null}
            <span ref={host} class="vpill-mark" aria-hidden="true" hidden={!!avatar || !!look} />
            {look && (
                <span ref={figure} class="vpill-mark">
                    <LookFace look={look} mood={face} size={20} />
                </span>
            )}
            {avatar && <img class="vpill-mark vpill-avatar" src={avatar} alt="" aria-hidden="true" />}
        </span>
    );
}

/** ScreenWave's mark and name, on the left of the island while the mode works. */
function ScreenMark() {
    return (
        <span class="vpill-agent is-screen">
            <ScreenOrb size={20} class="vpill-screen-mark" />
            <span class="vpill-agent-name">{SCREEN_NAME}</span>
        </span>
    );
}

function AgentMark({ agent }: { agent: PillAgent }) {
    return (
        <span class="vpill-agent">
            <span class="vpill-agent-mark" aria-hidden="true">
                {agent.mark === 'claude' ? (
                    <svg width="12" height="12" viewBox="0 0 12 12">
                        <path d="M6 1v10M1 6h10M2.5 2.5l7 7M9.5 2.5l-7 7" stroke="#d97757" stroke-width="1.6" stroke-linecap="round" />
                    </svg>
                ) : (
                    agent.name.slice(0, 2)
                )}
            </span>
            <span class="vpill-agent-name">{agent.name}</span>
        </span>
    );
}

function Level({ level }: { level: number }) {
    const value = Math.max(0, Math.min(1, level));
    // Six bars, the tallest in the middle. The voice begins there and runs to the ends, as in the dictation's pill: a
    // bar shows the loudness of a moment ago, the farther from the middle the longer ago.
    const now = useRef(value);
    now.current = value;
    const [bars, setBars] = useState<number[]>([value, 0, 0, 0]);
    useEffect(() => {
        const step = window.setInterval(() => {
            setBars((was) => (was.every((bar) => bar === now.current) ? was : [now.current, ...was.slice(0, 3)]));
        }, 110);
        return () => window.clearInterval(step);
    }, []);
    const shape = [0.45, 0.75, 1, 0.85, 0.6, 0.35];
    return (
        <span class="vpill-level" role="img" aria-label={tr.voice.listening}>
            {shape.map((part, index) => (
                <span key={index} style={{ transform: `scaleY(${Math.max(0.18, part * (0.25 + bars[Math.abs(index - 2)] * 0.95))})` }} />
            ))}
        </span>
    );
}

/**
 * A press on buttons that have only just come does not count (drip's PressGate): a question that drops in under a
 * click meant for something else is not answered by it. The time is when the press began, not when it ended.
 */
export const PRESS_AFTER_MS = 350;

function Buttons({ items, note }: { items: PillButton[]; note?: string }) {
    const came = useRef(performance.now());
    const pressed = useRef(0);
    return (
        <div class="vpill-buttons">
            {items.map((item, index) => (
                <button
                    key={index}
                    type="button"
                    class={`vpill-button is-${item.tone ?? 'dark'}`}
                    disabled={item.disabled || !item.act}
                    onPointerDown={() => (pressed.current = performance.now())}
                    onClick={(event) => {
                        // A key press has no pointer down: it counts. A pointer press counts once the buttons stood.
                        const at = event.detail > 0 ? pressed.current || performance.now() : Infinity;
                        pressed.current = 0;
                        if (at - came.current < PRESS_AFTER_MS) return;
                        item.act?.();
                    }}
                >
                    {item.tone === 'stop' && <span class="vpill-stop" aria-hidden="true" />}
                    {item.tone === 'screen' && <ScreenOrb size={16} />}
                    {item.label}
                </button>
            ))}
            {note && <span class="vpill-note">{note}</span>}
        </div>
    );
}

/** The hearing's language as a badge only when it is not the panel's (the owner's choice of 16.12): «EN» on a Russian panel. */
const otherLanguage = (code?: string): string | undefined => (code && code.split('-')[0].toLowerCase() !== language().split('-')[0].toLowerCase() ? code.toUpperCase() : undefined);

function Language({ code }: { code?: string }) {
    const shown = otherLanguage(code);
    return shown ? (
        <span class="vpill-lang" aria-label={tr.voice.pillLanguage(shown)}>
            {shown}
        </span>
    ) : null;
}

function Row({ row }: { row: PillRow }) {
    switch (row.t) {
        case 'hint':
            return <div class="vpill-hint">{row.text}</div>;
        case 'you':
            return (
                <div class="vpill-you">
                    <Language code={row.language} />
                    <span class="vpill-you-text">{row.text}</span>
                </div>
            );
        case 'words':
            return (
                <div class="vpill-words">
                    <Language code={row.language} />
                    {row.text}
                    <span class="vpill-caret" aria-hidden="true" />
                </div>
            );
        case 'title':
            return <div class="vpill-title">{row.text}</div>;
        case 'text':
            return <div class="vpill-text">{row.text}</div>;
        case 'sub':
            return <div class="vpill-sub">{row.text}</div>;
        case 'answer':
            return (
                <div class="vpill-text">
                    {row.said}
                    {row.now && <span class="vpill-now">{row.now}</span>}
                    {row.next && <span class="vpill-next">{row.next}</span>}
                </div>
            );
        case 'code':
            return <code class="vpill-code">{row.text}</code>;
        case 'buttons':
            return <Buttons items={row.items} note={row.note} />;
        case 'say':
            return (
                <div class="vpill-say">
                    <span class="vpill-sub">{row.label}</span>
                    {row.items.map((item) => (
                        <span key={item} class="vpill-say-chip">
                            {item}
                        </span>
                    ))}
                </div>
            );
    }
}

/**
 * Капсула в покое: работа ждёт ответа (лаймовый огонёк), разговор идёт в окне DuoWave (знак слушает), клавиша
 * «Сказать», которую капсула показывает под мышью, и нажатие.
 */
export interface PillLine {
    waiting: boolean;
    live: boolean;
    /** The mark's look in place of «listens»: a talk folded by a click beside thinks or speaks on (04.12). */
    face?: PillFace;
    hint?: string;
    /**
     * A timer of the computer counts down: its time left («2:59») where the key stands under the mouse, while no work
     * waits (stage 6 of docs/plans/agent-first-decisions.md). Under the mouse the key takes its place.
     */
    count?: string;
    /** What a screen reader says of the count: «Таймер: осталось 2:59». */
    countLabel?: string;
    tap: () => void;
}

/**
 * Как меняется вид (28.11, владелец, по Vorssaint — его поведение, не код: он под GPL-3.0; 01.12 по drip, MIT).
 * Раскрытие: старое содержимое уходит сразу, чёрная форма растёт на пружине, новое проявляется, пока она раскрывается
 * (с 0.08 с, 0.26 с, из масштаба 0.96 от верхней середины), строки одна за другой. Сворачивание в капсулу: старое гаснет
 * 0.12 с, пока форма уже сжимается без отскока; через 0.2 с подмена, и капсула проявляется за 0.14 с. Знак и агент
 * сменяют друг друга за 0.18 с. Внутри одного вида содержимое меняется на месте: новая строка проявляется, оставшиеся
 * стоят, высота идёт за ними на пружине, новое состояние знака «приземляется» с отскоком. Без размытия: оно рисуется
 * заново каждый кадр (01.12, владелец: остров мерцал). Содержимое у выреза стоит в своей итоговой ширине, форма только
 * открывает его: текст не перестраивается на ходу.
 */
const SWAP_MS = 200;

function quietMotion(): boolean {
    try {
        return matchMedia('(prefers-reduced-motion: reduce)').matches;
    } catch {
        return false;
    }
}

/** Вид пилюли: капсула, остров со знаком, остров работы агента. */
type Kind = 'line' | 'face' | 'agent';
const kindOf = (view: PillView | null): Kind => (!view ? 'line' : view.agent ? 'agent' : 'face');
/** Как появляется содержимое: из капсулы в остров, в капсулу, один остров на месте другого. */
type Entry = 'open' | 'rest' | 'swap';

/** An element's height in the layout with its padding, whatever transform draws it now. */
function layoutHeight(node: HTMLElement): number {
    const style = getComputedStyle(node);
    const height = parseFloat(style.height);
    if (!Number.isFinite(height)) return node.offsetHeight;
    if (style.boxSizing === 'border-box') return height;
    const px = (value: string) => parseFloat(value) || 0;
    return height + px(style.paddingTop) + px(style.paddingBottom) + px(style.borderTopWidth) + px(style.borderBottomWidth);
}

/**
 * Пилюля. `onSize` — её рамка после раскладки (у выреза страница полосы говорит её приложению, где остров ловит мышь).
 * У выреза остров и капсула — один и тот же элемент: он плавно растёт из капсулы и сворачивается в неё. `room` —
 * сколько места в окне: остров его не перерастает.
 *
 * Как в макете (доска «Chosen») и по правилам Dynamic Island: в верхней строке только знак слева и то, что идёт,
 * справа; у выреза между ними камера, и ничто не заходит под неё; весь текст — строками ниже, у выреза — под ним. Без
 * выреза остров висит в воздухе, все углы скруглены, как у пилюли над доком.
 */
export function Pill({
    view,
    place,
    notch = { width: 0, height: 0 },
    line,
    hovered = false,
    room,
    onSize,
    onHover,
}: {
    /** Что показать; null — у выреза капсула (`line`). */
    view: PillView | null;
    place: PillPlace;
    notch?: Notch;
    line?: PillLine;
    /** Мышь на пилюле: капсула чуть подрастает и показывает клавишу. */
    hovered?: boolean;
    room?: { width: number; height: number };
    onSize?: (width: number, height: number) => void;
    onHover?: (over: boolean) => void;
}) {
    // В капсулу — через короткую фазу ухода: старое гаснет в прежней ширине, форма уже сжимается.
    const latest = useRef(view);
    latest.current = view;
    const wanted = kindOf(view);
    const [drawnKind, setDrawnKind] = useState<Kind>(wanted);
    const timer = useRef(0);
    useEffect(() => () => window.clearTimeout(timer.current), []);
    const leaving = wanted === 'line' && drawnKind !== 'line' && !quietMotion();
    useEffect(() => {
        if (wanted === drawnKind) return;
        if (!leaving) {
            setDrawnKind(wanted);
            return;
        }
        if (timer.current) return;
        timer.current = window.setTimeout(() => {
            timer.current = 0;
            setDrawnKind(kindOf(latest.current));
        }, SWAP_MS);
    }, [wanted, drawnKind, leaving]);
    const kept = useRef(view);
    if (!leaving) kept.current = view;
    const shown = leaving ? kept.current : view;
    const shownKind = kindOf(shown);
    // Как появилось то, что видно сейчас: решается один раз, когда вид сменился, и держится, пока он не сменится.
    const entry = useRef<{ kind: Kind; how: Entry }>({ kind: shownKind, how: 'open' });
    if (entry.current.kind !== shownKind) {
        const how: Entry = shownKind === 'line' ? 'rest' : entry.current.kind === 'line' ? 'open' : 'swap';
        entry.current = { kind: shownKind, how };
    }

    const inner = useRef<HTMLDivElement>(null);
    const [height, setHeight] = useState<number | null>(null);
    // The capsule's key under the mouse: half of the mark, the gap and the key together, so the pair stands in the
    // middle whatever the key («⌥ L», «⌥ Space»).
    const keyRef = useRef<HTMLSpanElement>(null);
    const [keyHalf, setKeyHalf] = useState(16);
    useLayoutEffect(() => {
        const width = keyRef.current?.offsetWidth;
        if (width) setKeyHalf(Math.round((16 + 8 + width) / 2));
    }, [line?.hint]);
    // A timer's count stands where the key does, while the mouse is away and no work waits; measured the same way.
    const countRef = useRef<HTMLSpanElement>(null);
    const [countHalf, setCountHalf] = useState(16);
    const counting = !!line?.count && !line.waiting && !hovered;
    useLayoutEffect(() => {
        const width = countRef.current?.offsetWidth;
        if (width) setCountHalf(Math.round((16 + 8 + width) / 2));
    }, [line?.count?.length]);
    const atNotch = place === 'notch';
    const camera = atNotch && notch.width > 0;
    const rest = lineBox(notch, !!line?.waiting, hovered && !shown, line?.hint, line?.waiting ? undefined : line?.count);
    // Пока старое уходит, форма уже идёт к капсуле: её размер и место — капсулы.
    const target = leaving ? null : shown;
    const width = atNotch ? (target ? pillWidth(target, notch) : rest.width) : null;
    // Где верхний край: у выреза и остров, и капсула от края экрана; без выреза капсула в строке меню, остров от края.
    const y = atNotch ? (target ? islandTop(notch) : rest.top) : 0;
    const top = atNotch ? topOf(notch) : 40;
    // Ширина содержимого: итоговая, а пока старое уходит — та, в которой оно было.
    const contentWidth = useRef(width);
    if (!leaving) contentWidth.current = width;

    // Новое содержимое (у него свой ключ) меряется заново. Its layout height, not the drawn box: the content appears
    // from a smaller scale (ui/pill.css, vpill-enter-open), the drawn box at that moment is short, and a transform
    // does not wake the ResizeObserver to measure again. The island stayed short by about its bottom padding, the
    // buttons on its very edge (owner 01.12).
    useLayoutEffect(() => {
        const node = inner.current;
        if (!node) return;
        const measure = () => setHeight(Math.ceil(layoutHeight(node)));
        measure();
        const observer = new ResizeObserver(measure);
        observer.observe(node);
        return () => observer.disconnect();
    }, [shownKind]);

    useLayoutEffect(() => {
        if (onSize && height !== null) onSize(width ?? 0, height);
    }, [width, height]);

    // Не больше окна: остров — сколько влезает (окно у выреза одного размера, strip.rs, так что это только предел).
    // The capsule's height is its own (lineBox), not measured: its content fills it as it springs.
    const fullHeight = leaving || !shown ? rest.height : height;
    const boxWidth = width !== null && room ? Math.max(1, Math.min(width, room.width)) : width;
    const boxHeight = fullHeight !== null && room ? Math.max(1, Math.min(fullHeight, room.height)) : fullHeight;
    // Corners: the capsule is round at its ends, but beside the camera it is the notch itself, square at the top edge
    // and round below as the notch is (0.34 of its height, as Vorssaint's). The island at the edge has square top
    // corners and round bottom ones.
    const capsule = !shown || leaving;
    const expandedNow = !capsule && !!shown && shown.rows.length > 0;
    const lineRadius = Math.round(rest.height / 2);
    const restCorners: [number, number] = camera ? [0, Math.min(28, Math.round(rest.height * 0.34))] : [lineRadius, lineRadius];
    const corners: [number, number] | [null, null] = !atNotch
        ? [null, null]
        : capsule
          ? restCorners
          : expandedNow
            ? [0, 24]
            : camera
              ? [0, 18]
              : [18, 18];
    const section = useRef<HTMLElement>(null);
    const shoulderLeft = useRef<HTMLSpanElement>(null);
    const shoulderRight = useRef<HTMLSpanElement>(null);
    useShape(
        section,
        { width: boxWidth, height: boxHeight, y: atNotch ? y : null, top: corners[0], bottom: corners[1] },
        !shown,
        atNotch ? { left: shoulderLeft, right: shoulderRight } : undefined,
    );
    // The shoulders: where the island meets the top edge its sides curve out into it (owner 04.12, as Vorssaint's). Two
    // pieces beside the island, outside it, since it clips what crosses its edge; useShape sizes and places them. Both
    // are the right one, its black side against the island; the left one is mirrored (useShape), so that each starts
    // at the island's edge (see useShape).
    // ScreenWave's edge goes on along their curve, as the island's runs down its sides and round its corners
    // (fix 10 of docs/plans/continuous-talk-b9-fixes.md): one outline of what is seen, in its colour.
    const screenEdge = !leaving && shown?.screen ? ` is-screen is-screen-${shown.screen}` : '';
    const shoulder = (ref: typeof shoulderLeft) => (
        <span ref={ref} class={`vpill-shoulder${screenEdge}`} aria-hidden="true">
            <svg viewBox="0 0 10 10" preserveAspectRatio="none">
                <path d="M10 0H0V10A10 10 0 0 1 10 0Z" />
                {screenEdge && <path class="vpill-shoulder-edge" d="M0 10A10 10 0 0 1 10 0" />}
            </svg>
        </span>
    );
    const shoulders = atNotch && (
        <>
            {shoulder(shoulderLeft)}
            {shoulder(shoulderRight)}
        </>
    );
    const box = {
        '--pill-top': `${top}px`,
        '--camera-w': camera ? `${Math.round(notch.width)}px` : undefined,
    };
    const inside = atNotch && contentWidth.current !== null ? { width: `${contentWidth.current}px` } : undefined;
    const shape = atNotch ? (camera ? ' has-camera' : ' is-float') : '';
    const motion = leaving ? ' is-leaving' : '';
    const enter = ` enter-${entry.current.how}`;
    const hover = { onMouseEnter: () => onHover?.(true), onMouseLeave: () => onHover?.(false) };

    if (!shown) {
        const tap = line?.tap;
        return (
            <>
                <section
                    ref={section}
                    class={`vpill is-${place}${shape} is-line${motion}${line?.waiting ? ' is-waiting' : ''}${hovered ? ' is-hovered' : ''}`}
                    style={box}
                    role="button"
                    tabIndex={0}
                    aria-label={line?.waiting ? tr.voice.pillWaitingDot : counting && line?.countLabel ? line.countLabel : tr.voice.pillLine}
                    onClick={tap}
                    onKeyDown={tap ? pressKeys(tap) : undefined}
                    {...hover}
                >
                    {/* The content fills the capsule as it springs (not the new size at once), and the key opens by its
                        width: the mark slides aside smoothly instead of jumping down and left (owner 01.12). */}
                    <div ref={inner} key={shownKind} class={`vpill-in vpill-line-in${enter}${(hovered && line?.hint) || counting ? ' has-key' : ''}`}
                        style={{ width: '100%', height: '100%', '--key-half': `${counting ? countHalf : keyHalf}px` }}
                    >
                        <Face
                            face={line?.face ?? (line?.live ? 'listen' : 'idle')}
                            quiet={!hovered && !line?.live && !line?.face && !line?.waiting && !counting}
                        />
                        {line?.hint && (
                            <span ref={keyRef} class={`vpill-line-hint${hovered ? ' is-shown' : ''}`} aria-hidden={!hovered}>
                                {line.hint}
                            </span>
                        )}
                        {line?.count && (
                            <span ref={countRef} class={`vpill-line-hint vpill-line-count${counting ? ' is-shown' : ''}`} aria-hidden="true">
                                {line.count}
                            </span>
                        )}
                        {line?.waiting && <span class="vpill-line-dot" aria-hidden="true" />}
                    </div>
                </section>
                {shoulders}
            </>
        );
    }

    const rows = shown.rows;
    const expanded = rows.length > 0;
    const linkRows = !!shown.open && !rows.some((row) => row.t === 'buttons');

    const right = (
        <span class="vpill-right">
            {shown.level !== undefined && <Level level={shown.level} />}
            {shown.dots && (
                <span class="vpill-dots" aria-hidden="true">
                    <span />
                    <span />
                    <span />
                </span>
            )}
            {shown.where && (
                <span class={`vpill-where ${shown.where.out ? 'is-out' : 'is-own'}`} role="img" aria-label={shown.where.label} title={shown.where.label}>
                    {shown.where.out ? <KCloud size={15} /> : <KHome size={15} />}
                </span>
            )}
            {shown.wave && (
                <span class="vpill-wave" aria-hidden="true">
                    <span />
                    <span />
                    <span />
                    <span />
                    <span />
                </span>
            )}
            {shown.keycap && <span class="vpill-key">{shown.keycap}</span>}
            {shown.alert && <span class="vpill-alert" aria-hidden="true" />}
            {shown.check && (
                <span class="vpill-check">
                    <svg width="12" height="12" viewBox="0 0 24 24" aria-hidden="true">
                        <path d="M5 12.5l4.5 4.5L19 7.5" />
                    </svg>
                    {shown.check}
                </span>
            )}
            {shown.note && <span class="vpill-note">{shown.note}</span>}
            {shown.status && <span class={`vpill-status is-${shown.status}`} aria-hidden="true" />}
            {shown.close && (
                <button type="button" class="vpill-close" aria-label={tr.voice.hideStrip} onClick={shown.close}>
                    ×
                </button>
            )}
        </span>
    );

    const left = shown.screen ? <ScreenMark /> : shown.agent ? <AgentMark agent={shown.agent} /> : shown.face ? <Face face={shown.face} ring={shown.ring} open={shown.open} /> : <span />;

    const more = atNotch && shown.more && shown.more.count > 0 ? shown.more : null;
    return (
        <>
            <section
                ref={section}
                class={`vpill is-${place}${shape}${motion}${leaving ? ' is-line' : expanded ? ' is-open' : ''}${shown.screen ? ` is-screen is-screen-${shown.screen}` : ''}`}
                style={box}
                aria-live="polite"
                {...hover}
            >
                <div ref={inner} key={shownKind} class={`vpill-in${enter}`} style={inside}>
                    <div class="vpill-top">
                        <span class="vpill-left">{left}</span>
                        {camera && <span class="vpill-camera" aria-hidden="true" />}
                        {right}
                    </div>
                    {expanded && (
                        <div
                            class={`vpill-rows${linkRows ? ' is-link' : ''}`}
                            role={linkRows ? 'button' : undefined}
                            tabIndex={linkRows ? 0 : undefined}
                            aria-label={linkRows ? tr.voice.pillOpen : undefined}
                            onClick={linkRows ? shown.open : undefined}
                            onKeyDown={linkRows && shown.open ? pressKeys(shown.open) : undefined}
                        >
                            {rowKeys(rows).map(([key, row]) => (
                                <Row key={key} row={row} />
                            ))}
                        </div>
                    )}
                </div>
            </section>
            {shoulders}
            {more && (
                // Ещё дела: кружок справа от острова, снаружи (пилюля прячет всё, что выходит за её край).
                <button
                    type="button"
                    class="vpill-more"
                    style={{ left: `calc(50% + ${(boxWidth ?? 0) / 2 + 8}px)`, top: `${y + 2}px` }}
                    aria-label={tr.voice.pillMore(more.count)}
                    onClick={more.next}
                >
                    <span class="vpill-more-dot" aria-hidden="true" />
                    {more.count}
                </button>
            )}
        </>
    );
}

/** Сколько места справа от острова нужно кружку «ещё дела». */
export const PILL_MORE_ROOM = 50;

/** The box the island springs to: null leaves that part to the CSS (above the dock there is no width or place). */
interface Shape {
    width: number | null;
    height: number | null;
    y: number | null;
    /** The top corners' radius and the bottom ones'. */
    top: number | null;
    bottom: number | null;
}
const SHAPE_KEYS = ['width', 'height', 'y', 'top', 'bottom'] as const;

/**
 * Drives the island's box with springs that add up (voice/spring.ts, after drip): a new target mid-move adds a spring
 * and the box goes on from where it is, as fast as it was going. Before, CSS transitions on width and height started
 * again from rest at every change and the box jerked. The springs write the element's style each frame themselves: no
 * render of the page per frame. The place is a transform. Growing has the bounce, shrinking has none; the place and the
 * corners follow the height.
 */
function useShape(
    node: { current: HTMLElement | null },
    shape: Shape,
    calm = false,
    shoulders?: { left: { current: HTMLElement | null }; right: { current: HTMLElement | null } },
) {
    const springs = useRef<Partial<Record<(typeof SHAPE_KEYS)[number], SpringValue>>>({});
    const frame = useRef(0);
    const last = useRef(0);
    useEffect(
        () => () => {
            cancelAnimationFrame(frame.current);
            window.clearTimeout(last.current);
        },
        [],
    );
    useLayoutEffect(() => {
        const all = springs.current;
        const at = performance.now() / 1000;
        const still = quietMotion();
        const grows = (key: 'width' | 'height') => {
            const target = shape[key];
            const now = all[key];
            return target !== null && now !== undefined && target > now.target;
        };
        const springOf = (key: (typeof SHAPE_KEYS)[number]): Spring => {
            // The capsule at rest grows under the mouse without a bounce: its mark stands in its middle, and a bounce
            // shook it after the move had ended (owner 01.12).
            const set = !calm && grows(key === 'width' ? 'width' : 'height') ? ISLAND_SPRINGS.grow : ISLAND_SPRINGS.shrink;
            return key === 'width' ? set.width : set.height;
        };
        const chosen = Object.fromEntries(SHAPE_KEYS.map((key) => [key, springOf(key)])) as Record<(typeof SHAPE_KEYS)[number], Spring>;
        for (const key of SHAPE_KEYS) {
            const target = shape[key];
            if (target === null) {
                delete all[key];
                continue;
            }
            const value = all[key];
            if (!value) all[key] = new SpringValue(target);
            else if (still) value.jump(target);
            else value.animate(target, chosen[key], at);
        }
        const draw = () => {
            const element = node.current;
            const now = performance.now() / 1000;
            if (element) {
                const read = (key: (typeof SHAPE_KEYS)[number]) => all[key]?.value(now);
                const width = read('width');
                const height = read('height');
                const y = read('y');
                const top = read('top');
                const bottom = read('bottom');
                if (width !== undefined) element.style.width = `${Math.max(1, width).toFixed(2)}px`;
                if (height !== undefined) element.style.height = `${Math.max(1, height).toFixed(2)}px`;
                if (y !== undefined) element.style.transform = `translate(-50%, ${y.toFixed(2)}px)`;
                if (top !== undefined && bottom !== undefined) {
                    const t = Math.max(0, top).toFixed(2);
                    const b = Math.max(0, bottom).toFixed(2);
                    element.style.borderRadius = `${t}px ${t}px ${b}px ${b}px`;
                }
                if (shoulders && width !== undefined && height !== undefined && y !== undefined) {
                    // At the top edge with square top corners the shoulders show. A capsule floating in the menu bar,
                    // or round at the top, has none: they fade as it comes off the edge.
                    const off = Math.max(0, y, top ?? 0);
                    const seen = Math.max(0, 1 - off / 3);
                    const size = shoulderOf(height);
                    const half = Math.max(1, width) / 2;
                    // ScreenWave's edge leaves the island's side where the shoulder's curve takes it (ui/pill.css).
                    element.style.setProperty('--shoulder', `${(size * seen).toFixed(2)}px`);
                    // Each piece starts at the island's edge and goes outwards; the left one by a mirror. WebKit draws
                    // a small SVG from where it starts and cuts its width to whole pixels: the left piece, drawn
                    // from its outer side, ended a pixel short of the island and a light line stood between them
                    // (owner 04.12, while talking). Half a pixel under the island: no seam where both edges fall
                    // inside one pixel as the island moves.
                    const under = 0.5;
                    const pieces: Array<[HTMLElement | null, number, string]> = [
                        [shoulders.left.current, -half + under, ' scaleX(-1)'],
                        [shoulders.right.current, half - under, ''],
                    ];
                    for (const [piece, x, mirror] of pieces) {
                        if (!piece) continue;
                        piece.style.width = `${size.toFixed(2)}px`;
                        piece.style.height = `${size.toFixed(2)}px`;
                        piece.style.opacity = seen.toFixed(3);
                        piece.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px)${mirror}`;
                    }
                }
            }
            let moving = false;
            for (const key of SHAPE_KEYS) if (all[key] && !all[key]!.settled(now)) moving = true;
            frame.current = moving ? requestAnimationFrame(draw) : 0;
        };
        cancelAnimationFrame(frame.current);
        draw();
        // Frames may not come (a hidden window, a busy page): the box is put where it ends all the same.
        window.clearTimeout(last.current);
        const ends = SHAPE_KEYS.map((key) => all[key]?.end ?? null).filter((end): end is number => end !== null);
        if (ends.length) last.current = window.setTimeout(draw, (Math.max(...ends) - at) * 1000 + 40);
    }, [shape.width, shape.height, shape.y, shape.top, shape.bottom]);
}

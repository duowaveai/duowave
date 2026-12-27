// The parts of a card, drawn (docs/plans/bus.md, «Пульт»; docs/plans/widgets-apps.md, §1 «Kit 2»; the check is
// gateway/src/bus/cards.rs): a number with its change, a caption, a line, bars, series over time, tiles, a picture, a 3D
// model, clocks, countdown rings, shares, a ring of shares, rows, a feed, things in rows, a file, a progress bar, a
// field, buttons, a choice, a switch. An app's function returns the data, the panel draws it with the kit's parts.
// One drawing for every place: the cards of the desk, the chat and the workshop (card.tsx adds the look and the
// panel's pictures), and the window SDK's `Parts`, `Series`, `Donut`, `Rows`, `Feed` (sdk/index.tsx in the panel,
// frame/sdk.tsx in an app's window). Nothing here talks to the gateway: pictures, 3D models and files come through
// `CardMedia`, which each place gives its own.
// Colours of data are the theme's (shell/data-colors.ts): a series takes `--k-series-N` by its place, a `tone` is a
// meaning (`--k-tone-up`, `-down`, `-flat`).
// Two sizes (docs/plans/landing-chat-tasks.md, §4.2): the card's own, and the inline size (`density="inline"`) of a
// card inside an answer and of a question's peek. Which part is drawn in which place is the table of places.ts.

import { createContext, Fragment, type ComponentChildren, type FunctionComponent } from 'preact';
import { useContext, useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { locale, tr } from '../i18n';
import { KExternal } from '../kit/icons';
import { Button, CardActions, ChipButton, Chips, Input, Progress, Toggle } from '../kit/parts';
import { PARTS as DRAWN, ROWS, shownAt, type CardSize, type PartName } from './by-size';
import type { CardFile } from './file-part';
import { INLINE_MOST, PARTS, PEEK_ITEMS } from './places';
import '../kit/areas/cards.css';
import './cards.css';

export type Tone = 'up' | 'down' | 'flat';

/** A picture of the app's own folder (`name`) or of the home's by the app's link (`address: files/…`). */
export interface PictureRef {
    name?: string;
    address?: string;
}

/** A named series: its points, the period before (dashed, or a ghost bar) and a meaning in place of its colour. */
export interface SeriesLine {
    name: string;
    points: number[];
    previous?: number[];
    tone?: Tone;
}

/** The part `series`: one set of lines, or 2–3 sets switched by tabs above the chart. */
export interface SeriesPart {
    kind?: 'line' | 'bars' | 'stacked';
    /** Shown after the values under the finger: «₽», «%», «кг». */
    unit?: string;
    labels?: string[];
    lines?: SeriesLine[];
    tabs?: Array<{ name: string; labels?: string[]; lines: SeriesLine[] }>;
}

/** The part `donut`: shares in a ring, a big value and a short text in the middle. */
export interface DonutPart {
    parts: Array<{ label: string; value: number; tone?: Tone }>;
    value?: string;
    text?: string;
}

/** An entry of the part `feed`: who, when, the text, a small picture, a count; `tap` makes it a button. */
export interface FeedEntry {
    who: string;
    text: string;
    time?: string;
    picture?: PictureRef;
    count?: number;
    tap?: string;
    with?: unknown;
}

/** A row of the part `rows`: up to two actions or a switch at its end, a round initial at its start. */
export interface RowPart {
    text: string;
    value?: string;
    time?: string;
    delta?: { text: string; tone?: Tone };
    mark?: string;
    tap?: string;
    with?: unknown;
    who?: string;
    actions?: Array<{ text: string; tap: string; with?: unknown; tone?: 'main' | 'danger' }>;
    toggle?: { on: boolean; tap: string; with?: unknown };
}

/** A thing of the part `items`: a small picture, the title, a line under it, its site, the value, a bar, buttons. */
export interface ItemPart {
    title: string;
    sub?: string;
    value?: string;
    picture?: PictureRef;
    /** The site's own icon when its page named no picture (the gateway's, mcp/link_pictures.rs): drawn small, as a sign. */
    mark?: PictureRef;
    /** `https://` only: opens in the person's browser. */
    link?: string;
    button?: { text: string; tap: string; with?: unknown };
    buttons?: Array<{ text: string; tap: string; with?: unknown }>;
    /** 0…1: a thin bar under the title. */
    progress?: number;
    /** The one picked of the list (docs/plans/projects-board.md, §8): ringed, «выбрано». */
    picked?: boolean;
}

/** A table to compare (docs/plans/projects-board.md, §8): up to 6 heads, up to 12 rows of as many cells, one picked. */
export interface TablePart {
    head: string[];
    rows: string[][];
    picked?: number;
}

export interface CardData {
    big?: string;
    delta?: { text: string; tone?: Tone };
    cap?: string;
    line?: { points: number[]; area?: boolean; tone?: Tone };
    bars?: { points: number[]; labels?: string[]; tone?: Tone };
    series?: SeriesPart;
    tiles?: Array<{ label: string; value: string; tap?: string; with?: unknown }>;
    /** Of the app's own folder (`name`) or of the home's by the app's link (`address: files/…`). */
    picture?: PictureRef & { caption?: string };
    /** A `.glb` 3D model (media/model3d.tsx): its own or of the home; `poster`, a picture while it loads and where 3D is not. */
    model3d?: PictureRef & { poster?: PictureRef; caption?: string };
    clocks?: Array<{ label: string; offset: number }>;
    rings?: Array<{ label: string; endsAt: string; total?: number }>;
    shares?: { parts: Array<{ label: string; value: number }> };
    donut?: DonutPart;
    rows?: RowPart[];
    feed?: FeedEntry[];
    /** Things in rows, up to 10. */
    items?: ItemPart[];
    table?: TablePart;
    /** A file of the home's folders: «Открыть» and «Сохранить в «Документы»» (file-part.tsx). */
    file?: CardFile;
    progress?: { value: number; text?: string };
    input?: { placeholder?: string; submit: string; max?: number };
    /** `app`: the phone's app around this page gives this yes, on its own screen (phone-app.ts). */
    buttons?: Array<{ text: string; tap: string; with?: unknown; ink?: boolean; app?: boolean }>;
    choice?: { options: Array<{ id: string; text: string }>; selected?: string; tap: string };
    toggle?: { text: string; on: boolean; tap: string };
    empty?: string;
    say?: string;
    /** The look of the whole widget (look.tsx): a scene, colours, a picture behind, the colour of the words. */
    look?: unknown;
}

/** The parts of the card language (places.ts keeps the list beside the table of places). */
export { PARTS };

/** A function's answer as a card: itself or its field `card`. Not a card: null. */
export function cardOf(answer: unknown): CardData | null {
    if (!answer || typeof answer !== 'object' || Array.isArray(answer)) return null;
    const inner = (answer as { card?: unknown }).card;
    const card = inner && typeof inner === 'object' && !Array.isArray(inner) ? inner : answer;
    return Object.keys(card as object).some((key) => PARTS.includes(key)) ? (card as CardData) : null;
}

/** A button of the card is pressed: the app's function and what to give it. */
export type Tap = (fn: string, input?: unknown) => void;

/**
 * What a place draws pictures, 3D models and files with: the panel's cards through the media engine (card.tsx), an
 * app's window through its bridge (frame/sdk.tsx). A part whose drawer is missing is left out.
 */
export interface CardMedia {
    /** The part `picture`, wide. */
    Picture?: FunctionComponent<{ picture: PictureRef & { caption?: string } }>;
    /** A small square picture of a thing or a feed entry, `size` px across the source. */
    Thumb?: FunctionComponent<{ picture: PictureRef; size: number; class: string }>;
    Model?: FunctionComponent<{ part: NonNullable<CardData['model3d']> }>;
    File?: FunctionComponent<{ file: CardFile }>;
}

export const CardMediaContext = createContext<CardMedia>({});

/**
 * Where a card's parts stand: the desk and an app's window (`desk`), or a place of the chat (`chat`, cards/line-card.tsx).
 * In the chat a ring past its end says «Таймер до 08:17» (a station's timer: the hub never sees it ring), and with less
 * motion asked for it stands still.
 */
export type CardSetting = 'desk' | 'chat';
export const CardSettingContext = createContext<CardSetting>('desk');

const STILL = '(prefers-reduced-motion: reduce)';

/** Whether the person asked for less motion; it follows the system's switch. */
export function useStill(): boolean {
    const [still, setStill] = useState(() => typeof matchMedia === 'function' && matchMedia(STILL).matches);
    useEffect(() => {
        if (typeof matchMedia !== 'function') return;
        const query = matchMedia(STILL);
        const change = (): void => setStill(query.matches);
        query.addEventListener('change', change);
        return () => query.removeEventListener('change', change);
    }, []);
    return still;
}

const isObject = (value: unknown): value is Record<string, unknown> => !!value && typeof value === 'object' && !Array.isArray(value);

export const numbers = (points: unknown): number[] => (Array.isArray(points) ? points.filter((point): point is number => typeof point === 'number' && Number.isFinite(point)) : []);

const strings = (values: unknown): string[] => (Array.isArray(values) ? values.map((value) => (typeof value === 'string' ? value : value == null ? '' : String(value))) : []);

/** A number for a hint: «1 234,5». */
const shown = (value: number): string => value.toLocaleString(locale(), { maximumFractionDigits: 2 });

/** A number with its unit, kept on one line: «1 234 ₽». */
const withUnit = (value: number, unit: string): string => (unit ? `${shown(value)} ${unit}` : shown(value));

const TONES = ['up', 'down', 'flat'];

/** The colour of a mark: its meaning when it has one, else the theme's series by its place. */
export const colorOf = (tone: unknown, index: number): string =>
    typeof tone === 'string' && TONES.includes(tone) ? `var(--k-tone-${tone})` : `var(--k-series-${(index % 6) + 1})`;

/** A series with points to draw: what `series` holds after the panel's own limits. */
interface Drawn {
    name: string;
    points: number[];
    previous: number[] | null;
    color: string;
}

interface DrawnSet {
    name: string;
    labels: string[];
    lines: Drawn[];
}

type Kind = 'line' | 'bars' | 'stacked';

const kindOf = (series: SeriesPart): Kind => (series.kind === 'bars' || series.kind === 'stacked' ? series.kind : 'line');

/** The sets of a `series` (one without tabs), each with 1–4 lines that have points. */
function setsOf(series: SeriesPart, kind: Kind): DrawnSet[] {
    const most = kind === 'line' ? 200 : 60;
    const tabs = Array.isArray(series.tabs) ? series.tabs.filter(isObject).slice(0, 3) : [];
    const raw = tabs.length > 0 ? tabs : [{ name: '', labels: series.labels, lines: series.lines }];
    return raw
        .map((set) => ({
            name: typeof set.name === 'string' ? set.name : '',
            labels: strings(set.labels ?? series.labels).slice(0, most),
            lines: (Array.isArray(set.lines) ? (set.lines as unknown[]) : [])
                .slice(0, 4)
                .map((line, index) => {
                    const one = isObject(line) ? line : {};
                    const previous = kind === 'stacked' ? [] : numbers(one.previous).slice(0, most);
                    return {
                        name: typeof one.name === 'string' ? one.name : '',
                        points: numbers(one.points).slice(0, most),
                        previous: previous.length > 0 ? previous : null,
                        color: colorOf(one.tone, index),
                    };
                })
                .filter((line) => line.points.length > 0),
        }))
        .filter((set) => set.lines.length > 0);
}

/** Whether the card has a part the panel draws: without one it says «nothing yet». */
export function drawable(card: CardData): boolean {
    const series = isObject(card.series) ? setsOf(card.series, kindOf(card.series)) : [];
    // Shares with no value above zero draw nothing, in a ring and in a bar alike.
    const shared = (one: unknown): boolean => isObject(one) && Array.isArray(one.parts) && one.parts.some((part) => isObject(part) && typeof part.value === 'number' && part.value > 0);
    return Boolean(
        card.big ||
            card.cap ||
            numbers(card.line?.points).length > 1 ||
            numbers(card.bars?.points).length > 0 ||
            series.length > 0 ||
            card.tiles?.length ||
            card.picture?.name ||
            card.picture?.address ||
            card.model3d?.name ||
            card.model3d?.address ||
            card.clocks?.length ||
            card.rings?.length ||
            shared(card.shares) ||
            shared(card.donut) ||
            card.rows?.length ||
            (Array.isArray(card.feed) && card.feed.length > 0) ||
            card.items?.length ||
            (isObject(card.table) && Array.isArray(card.table.head) && card.table.head.length > 0) ||
            card.file?.address ||
            card.progress ||
            card.input ||
            card.buttons?.length ||
            card.choice ||
            card.toggle,
    );
}

/** An id for an SVG gradient, unique in the document (frames and plugins each render their own tree). */
let gradients = 0;
const useGradientId = (): string => useState(() => `k-cards-fill-${(gradients += 1)}`)[0];

/** The pointer's place along the chart, 0…1. */
function shareAlong(event: PointerEvent, box: HTMLElement | null): number | null {
    const rect = box?.getBoundingClientRect();
    if (!rect || rect.width === 0) return null;
    return Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
}

function Line({ points, area, tone }: { points: number[]; area?: boolean; tone?: Tone }) {
    const box = useRef<HTMLDivElement>(null);
    const [at, setAt] = useState<number | null>(null);
    const fill = useGradientId();
    if (points.length < 2) return null;
    const color = colorOf(tone, 0);
    const min = Math.min(...points);
    const max = Math.max(...points);
    const span = max - min || 1;
    const x = (index: number): number => (index / (points.length - 1)) * 100;
    const y = (value: number): number => 4 + (1 - (value - min) / span) * 92;
    const path = points.map((value, index) => `${index === 0 ? 'M' : 'L'}${x(index).toFixed(2)},${y(value).toFixed(2)}`).join(' ');
    const move = (event: PointerEvent): void => {
        const share = shareAlong(event, box.current);
        if (share != null) setAt(Math.round(share * (points.length - 1)));
    };
    return (
        <div ref={box} class="k-cards-chart" onPointerMove={(event) => move(event as PointerEvent)} onPointerDown={(event) => move(event as PointerEvent)} onPointerLeave={() => setAt(null)}>
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={tr.cards.lineLabel(shown(points[0]), shown(points[points.length - 1]), shown(min), shown(max))}>
                {area && (
                    <>
                        <defs>
                            <linearGradient id={fill} x1="0" y1="0" x2="0" y2="1">
                                <stop offset="0" style={{ stopColor: color, stopOpacity: 0.24 }} />
                                <stop offset="1" style={{ stopColor: color, stopOpacity: 0 }} />
                            </linearGradient>
                        </defs>
                        <path d={`${path} L100,100 L0,100 Z`} fill={`url(#${fill})`} stroke="none" />
                    </>
                )}
                <path d={path} class="k-cards-stroke" style={{ stroke: color }} vector-effect="non-scaling-stroke" />
                {at != null && <line x1={x(at)} x2={x(at)} y1="0" y2="100" class="k-cards-cursor" vector-effect="non-scaling-stroke" />}
            </svg>
            {at != null && (
                <span class="k-cards-tip" style={{ left: `${x(at)}%` }}>
                    {shown(points[at])}
                </span>
            )}
        </div>
    );
}

function Bars({ points, labels, tone }: { points: number[]; labels?: string[]; tone?: Tone }) {
    const [at, setAt] = useState<number | null>(null);
    if (points.length === 0) return null;
    const max = Math.max(...points.map(Math.abs)) || 1;
    return (
        <div>
            <div class="k-cards-chart k-cards-bars" style={{ '--k-mark': colorOf(tone, 0) }} onPointerLeave={() => setAt(null)} role="img" aria-label={tr.cards.barsLabel(points.map(shown).join(', '))}>
                {points.map((value, index) => (
                    <span
                        key={index}
                        class={`k-cards-bar${at == null || at === index ? '' : ' is-dim'}`}
                        onPointerEnter={() => setAt(index)}
                        onPointerDown={() => setAt(index)}
                        style={{ height: `${Math.max(2, (Math.abs(value) / max) * 100)}%` }}
                    />
                ))}
                {at != null && (
                    <span class="k-cards-tip" style={{ left: `${((at + 0.5) / points.length) * 100}%` }}>
                        {labels?.[at] ? `${labels[at]}: ` : ''}
                        {shown(points[at])}
                    </span>
                )}
            </div>
            {labels && labels.length > 0 && (
                <div class="k-cards-labels">
                    {points.map((_, index) => (
                        <span key={index}>{labels[index] ?? ''}</span>
                    ))}
                </div>
            )}
        </div>
    );
}

/** What a chart says to a screen reader: each series from its first value to its last, its lowest and highest. */
function seriesWords(set: DrawnSet, unit: string): string {
    return set.lines
        .map((line) => {
            const words = tr.cards.lineLabel(
                withUnit(line.points[0], unit),
                withUnit(line.points[line.points.length - 1], unit),
                withUnit(Math.min(...line.points), unit),
                withUnit(Math.max(...line.points), unit),
            );
            return line.name ? `${line.name}. ${words}` : words;
        })
        .join('. ');
}

/** Which of `n` labels stand under a chart: all up to `most`, else every k-th, ending on the last one where a step can. */
function pickedLabels(n: number, most: number): number[] {
    if (n <= most) return Array.from({ length: n }, (_, index) => index);
    const least = Math.ceil((n - 1) / (most - 1));
    const step = [least, least + 1, least + 2].find((one) => (n - 1) % one === 0) ?? least;
    return Array.from({ length: Math.floor((n - 1) / step) + 1 }, (_, index) => index * step);
}

/** The x labels under a chart: all that fit, else at an even step; `x` places each (in % of the width). */
function Labels({ labels, count, x, most, edges }: { labels: string[]; count: number; x: (index: number) => number; most: number; edges: boolean }) {
    const n = Math.min(labels.length, count);
    if (n === 0) return null;
    const picked = pickedLabels(n, most);
    return (
        <div class="k-cards-plot-x" aria-hidden="true">
            {picked.map((index) => (
                <span
                    key={index}
                    class={edges && index === 0 ? 'is-first' : edges && index === count - 1 ? 'is-last' : undefined}
                    style={{ left: `${x(index)}%`, maxWidth: `${Math.floor(100 / picked.length)}%` }}
                >
                    {labels[index]}
                </span>
            ))}
        </div>
    );
}

/** Space between the hint and the point it tells of, px. */
const TIP_GAP = 10;

/**
 * The hint under the finger: the label, each series' value with the unit and the one before, the sum of a stack. It
 * stands beside the point on the side with more room and never leaves the plot: measured, then placed.
 */
function SeriesTip({ set, at, left, unit, stacked }: { set: DrawnSet; at: number; left: number; unit: string; stacked: boolean }) {
    const tip = useRef<HTMLDivElement>(null);
    const [place, setPlace] = useState<number | null>(null);
    useLayoutEffect(() => {
        const box = tip.current?.parentElement;
        if (!tip.current || !box) return;
        const width = tip.current.offsetWidth;
        const room = box.clientWidth;
        const point = (left / 100) * room;
        const wanted = left > 50 ? point - TIP_GAP - width : point + TIP_GAP;
        setPlace(Math.round(Math.max(0, Math.min(room - width, wanted))));
    }, [left, at]);
    const label = set.labels[at];
    const many = set.lines.length > 1;
    const total = set.lines.reduce((sum, line) => sum + Math.max(0, line.points[at] ?? 0), 0);
    return (
        <div ref={tip} class="k-cards-plot-tip" style={{ left: `${place ?? 0}px`, visibility: place == null ? 'hidden' : undefined }}>
            {label && <span class="k-cards-plot-tip-head">{label}</span>}
            {set.lines.map((line, index) => {
                const value = line.points[at];
                const was = line.previous?.[at];
                if (value === undefined && was === undefined) return null;
                return (
                    <span key={index} class="k-cards-plot-tip-row">
                        <i style={{ background: line.color }} aria-hidden="true" />
                        {many && <span class="k-cards-plot-tip-name">{line.name}</span>}
                        {value !== undefined && <b>{withUnit(value, unit)}</b>}
                        {was !== undefined && <span class="k-cards-plot-tip-was">{tr.cards.was(withUnit(was, unit))}</span>}
                    </span>
                );
            })}
            {stacked && many && (
                <span class="k-cards-plot-tip-row is-total">
                    <span class="k-cards-plot-tip-name">{tr.cards.total}</span>
                    <b>{withUnit(total, unit)}</b>
                </span>
            )}
        </div>
    );
}

/** Lines of a set: the previous period dashed under them, a soft area under a single line, a dot at the end. */
function SeriesLines({ set, unit }: { set: DrawnSet; unit: string }) {
    const box = useRef<HTMLDivElement>(null);
    const [at, setAt] = useState<number | null>(null);
    const fill = useGradientId();
    const count = Math.max(...set.lines.map((line) => Math.max(line.points.length, line.previous?.length ?? 0)));
    const values = set.lines.flatMap((line) => [...line.points, ...(line.previous ?? [])]);
    const min = Math.min(...values);
    const max = Math.max(...values);
    const pad = (max - min) * 0.08 || Math.abs(max) * 0.1 || 1;
    const lo = min - pad;
    const hi = max + pad;
    const x = (index: number): number => (count > 1 ? (index / (count - 1)) * 100 : 50);
    const y = (value: number): number => (1 - (value - lo) / (hi - lo)) * 100;
    const path = (points: number[]): string => points.map((value, index) => `${index === 0 ? 'M' : 'L'}${x(index).toFixed(2)},${y(value).toFixed(2)}`).join(' ');
    const move = (event: PointerEvent): void => {
        const share = shareAlong(event, box.current);
        if (share != null) setAt(Math.round(share * (count - 1)));
    };
    const single = set.lines.length === 1 ? set.lines[0] : null;
    return (
        <div class="k-cards-plot">
            <div
                ref={box}
                class="k-cards-plot-area"
                role="img"
                aria-label={seriesWords(set, unit)}
                onPointerMove={(event) => move(event as PointerEvent)}
                onPointerDown={(event) => move(event as PointerEvent)}
                onPointerLeave={() => setAt(null)}
            >
                <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                    {[25, 50, 75].map((level) => (
                        <line key={level} class="k-cards-grid" x1="0" x2="100" y1={level} y2={level} vector-effect="non-scaling-stroke" />
                    ))}
                    {set.lines.map((line, index) =>
                        line.previous && line.previous.length > 1 ? <path key={`was-${index}`} class="k-cards-was" d={path(line.previous)} style={{ stroke: line.color }} vector-effect="non-scaling-stroke" /> : null,
                    )}
                    {at != null && <line class="k-cards-cursor" x1={x(at)} x2={x(at)} y1="0" y2="100" vector-effect="non-scaling-stroke" />}
                </svg>
                {/* The lines of now come in from the left once: their own layer, clipped while they come. */}
                <svg class="k-cards-plot-now" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                    {single && single.points.length > 1 && (
                        <>
                            <defs>
                                <linearGradient id={fill} x1="0" y1="0" x2="0" y2="1">
                                    <stop offset="0" style={{ stopColor: single.color, stopOpacity: 0.22 }} />
                                    <stop offset="1" style={{ stopColor: single.color, stopOpacity: 0 }} />
                                </linearGradient>
                            </defs>
                            <path d={`${path(single.points)} L${x(single.points.length - 1).toFixed(2)},100 L0,100 Z`} fill={`url(#${fill})`} stroke="none" />
                        </>
                    )}
                    {set.lines.map((line, index) =>
                        line.points.length > 1 ? <path key={index} class="k-cards-now" d={path(line.points)} style={{ stroke: line.color }} vector-effect="non-scaling-stroke" /> : null,
                    )}
                </svg>
                {set.lines.map((line, index) => {
                    const where = at ?? line.points.length - 1;
                    const value = line.points[where];
                    if (value === undefined) return null;
                    return <i key={index} class={`k-cards-dot${at == null ? ' is-last' : ''}`} style={{ left: `${x(where)}%`, top: `${y(value)}%`, background: line.color }} aria-hidden="true" />;
                })}
                {at != null && <SeriesTip set={set} at={at} left={x(at)} unit={unit} stacked={false} />}
            </div>
            <Labels labels={set.labels} count={count} x={x} most={7} edges />
        </div>
    );
}

/** Bars of a set: grouped (the previous period a ghost behind each bar) or stacked with a gap between the parts. */
function SeriesBars({ set, unit, stacked }: { set: DrawnSet; unit: string; stacked: boolean }) {
    const [at, setAt] = useState<number | null>(null);
    const count = Math.max(...set.lines.map((line) => Math.max(line.points.length, line.previous?.length ?? 0)));
    const totalAt = (index: number): number => set.lines.reduce((sum, line) => sum + Math.max(0, line.points[index] ?? 0), 0);
    let lo = 0;
    let hi = 0;
    if (stacked) for (let index = 0; index < count; index += 1) hi = Math.max(hi, totalAt(index));
    else {
        const values = set.lines.flatMap((line) => [...line.points, ...(line.previous ?? [])]);
        lo = Math.min(0, ...values);
        hi = Math.max(0, ...values);
    }
    if (hi - lo <= 0) hi = lo + 1;
    const zero = (-lo / (hi - lo)) * 100;
    const size = (value: number): string => `${(Math.abs(value) / (hi - lo)) * 100}%`;
    // A bar grows from the zero line: up for a gain, down for a loss.
    const place = (value: number) => (value >= 0 ? { bottom: `${zero}%`, height: size(value) } : { top: `${100 - zero}%`, height: size(value) });
    const x = (index: number): number => ((index + 0.5) / count) * 100;
    return (
        <div class="k-cards-plot">
            <div class={`k-cards-plot-area k-cards-cols${at != null ? ' is-pointing' : ''}`} role="img" aria-label={seriesWords(set, unit)} onPointerLeave={() => setAt(null)}>
                <svg class="k-cards-plot-grid" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                    {[25, 50, 75].map((level) => (
                        <line key={level} class="k-cards-grid" x1="0" x2="100" y1={level} y2={level} vector-effect="non-scaling-stroke" />
                    ))}
                    {lo < 0 && <line class="k-cards-zero" x1="0" x2="100" y1={100 - zero} y2={100 - zero} vector-effect="non-scaling-stroke" />}
                </svg>
                {Array.from({ length: count }, (_, index) => (
                    <div key={index} class={`k-cards-col${at === index ? ' is-at' : ''}`} onPointerEnter={() => setAt(index)} onPointerDown={() => setAt(index)}>
                        {stacked ? (
                            <span class="k-cards-stack" style={{ height: size(totalAt(index)) }}>
                                {set.lines.map((line, part) => {
                                    const value = Math.max(0, line.points[index] ?? 0);
                                    return value > 0 ? <i key={part} style={{ flexGrow: value, background: line.color }} /> : null;
                                })}
                            </span>
                        ) : (
                            set.lines.map((line, part) => {
                                const value = line.points[index];
                                const was = line.previous?.[index];
                                return (
                                    <span key={part} class="k-cards-slot">
                                        {was !== undefined && <i class={`k-cards-ghost${was < 0 ? ' is-below' : ''}`} style={{ ...place(was), background: line.color }} />}
                                        {value !== undefined && (
                                            <i class={`k-cards-col-bar${line.previous ? ' is-narrow' : ''}${value < 0 ? ' is-below' : ''}`} style={{ ...place(value), background: line.color }} />
                                        )}
                                    </span>
                                );
                            })
                        )}
                    </div>
                ))}
                {at != null && <SeriesTip set={set} at={at} left={x(at)} unit={unit} stacked={stacked} />}
            </div>
            <Labels labels={set.labels} count={count} x={x} most={12} edges={false} />
        </div>
    );
}

/** The part `series`: 1–4 named series as lines, grouped bars or a stack; 2–3 sets switched by tabs. */
export function Series({ series }: { series: SeriesPart }) {
    const [tab, setTab] = useState(0);
    const kind = kindOf(series);
    const sets = setsOf(series, kind);
    if (sets.length === 0) return null;
    const now = Math.min(tab, sets.length - 1);
    const set = sets[now];
    const unit = typeof series.unit === 'string' ? series.unit.slice(0, 12) : '';
    const previous = set.lines.some((line) => line.previous);
    return (
        <div class="k-cards-series">
            {sets.length > 1 && (
                <div class="k-seg k-cards-tabs" role="group" aria-label={tr.cards.setsLabel}>
                    {sets.map((one, index) => (
                        <button key={index} type="button" class={`k-seg-item${index === now ? ' is-on' : ''}`} aria-pressed={index === now} onClick={() => setTab(index)}>
                            {one.name || String(index + 1)}
                        </button>
                    ))}
                </div>
            )}
            {kind === 'line' ? <SeriesLines key={now} set={set} unit={unit} /> : <SeriesBars key={now} set={set} unit={unit} stacked={kind === 'stacked'} />}
            {(set.lines.length > 1 || previous) && (
                <ul class="k-cards-legend">
                    {set.lines.map((line, index) => (
                        <li key={index}>
                            <i style={{ background: line.color }} />
                            {line.name}
                        </li>
                    ))}
                    {previous && (
                        <li>
                            <i class={kind === 'line' ? 'k-cards-legend-was' : 'k-cards-legend-ghost'} />
                            {tr.cards.previousPeriod}
                        </li>
                    )}
                </ul>
            )}
        </div>
    );
}

/** Per cent of a whole, as the kit writes it: «72 %». */
const percentOf = (value: number, total: number): string => `${Math.round((value / total) * 100)} %`;

/** The time now, read again every `every` ms. */
function useNowEvery(every: number): number {
    const [now, setNow] = useState(Date.now());
    useEffect(() => {
        const timer = window.setInterval(() => setNow(Date.now()), every);
        return () => window.clearInterval(timer);
    }, [every]);
    return now;
}

/** A clock's time by its offset from UTC: «16:41». */
const clockAt = (now: number, offset: unknown): string => {
    const there = new Date(now + (Number(offset) || 0) * 60_000);
    return `${String(there.getUTCHours()).padStart(2, '0')}:${String(there.getUTCMinutes()).padStart(2, '0')}`;
};

/** Clocks: the time by its offset from UTC, ticking every 20 s. */
function Clocks({ clocks }: { clocks: NonNullable<CardData['clocks']> }) {
    const now = useNowEvery(20_000);
    return (
        <div class="k-cards-clocks">
            {clocks.map((clock, index) => (
                <div key={index} class="k-cards-clock">
                    <b>{clockAt(now, clock.offset)}</b>
                    <span class="k-small">{clock.label}</span>
                </div>
            ))}
        </div>
    );
}

/** The time left of a countdown: «2:58», «1:04:10». */
export const timeLeft = (ms: number): string => {
    const total = Math.max(0, Math.ceil(ms / 1000));
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    const seconds = total % 60;
    return hours > 0 ? `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}` : `${minutes}:${String(seconds).padStart(2, '0')}`;
};

/** A clock time of a moment, as the panel's language writes it: «08:17». */
export const clockOf = (at: number): string => new Date(at).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });

/**
 * What a ring says of its time: the time left while it runs. Past its end: «готово» on the desk, «Таймер до 08:17» in
 * the chat, never «Прозвенел» (a station rings its timer alone, and a cancel Yandex took is not seen).
 */
function ringWords(remaining: number, end: number, setting: CardSetting): string {
    if (remaining > 0) return timeLeft(remaining);
    return setting === 'chat' && Number.isFinite(end) ? tr.cards.timerUntil(clockOf(end)) : tr.cards.ready;
}

/** The time now, ticking every second while one of the ends is ahead. */
function useCountdown(ends: number[]): number {
    const [now, setNow] = useState(Date.now());
    const running = ends.some((end) => Number.isFinite(end) && end > now);
    useEffect(() => {
        if (!running) return;
        const timer = window.setInterval(() => setNow(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, [running]);
    return now;
}

/**
 * The share of a ring still left, 0…1. In the chat, with less motion asked for, the ring stands still: whole while it
 * runs, empty after. The digits still count.
 */
function ringShare(ring: { total?: number }, remaining: number, still: boolean): number {
    if (still) return remaining > 0 ? 1 : 0;
    return ring.total && ring.total > 0 ? Math.min(1, Math.max(0, remaining / (ring.total * 1000))) : remaining > 0 ? 1 : 0;
}

/** Countdown rings: they tick every second while one of them runs. */
function Rings({ rings }: { rings: NonNullable<CardData['rings']> }) {
    const setting = useContext(CardSettingContext);
    const still = useStill() && setting === 'chat';
    const ends = rings.map((ring) => Date.parse(ring.endsAt));
    const now = useCountdown(ends);
    const radius = 26;
    const around = 2 * Math.PI * radius;
    return (
        <div class="k-cards-rings">
            {rings.map((ring, index) => {
                const remaining = Number.isFinite(ends[index]) ? ends[index] - now : 0;
                const share = ringShare(ring, remaining, still);
                return (
                    <div key={index} class="k-cards-ring">
                        <svg viewBox="0 0 64 64" aria-hidden="true">
                            <circle class="k-cards-ring-track" cx="32" cy="32" r={radius} fill="none" stroke-width="6" />
                            <circle class="k-cards-ring-left" cx="32" cy="32" r={radius} fill="none" stroke-width="6" stroke-linecap="round" stroke-dasharray={`${around}`} stroke-dashoffset={`${around * (1 - share)}`} transform="rotate(-90 32 32)" />
                        </svg>
                        <b>{ringWords(remaining, ends[index], setting)}</b>
                        <span class="k-small">{ring.label}</span>
                    </div>
                );
            })}
        </div>
    );
}

function Shares({ parts }: { parts: Array<{ label: string; value: number }> }) {
    const kept = parts.filter((part) => typeof part.value === 'number' && part.value > 0).slice(0, 6);
    const total = kept.reduce((sum, part) => sum + part.value, 0);
    if (total <= 0) return null;
    return (
        <div>
            <div class="k-cards-shares" role="img" aria-label={kept.map((part) => `${part.label} ${percentOf(part.value, total)}`).join(', ')}>
                {kept.map((part, index) => (
                    <span key={index} title={`${part.label}: ${shown(part.value)} (${percentOf(part.value, total)})`} style={{ flexGrow: part.value, background: colorOf(null, index) }} />
                ))}
            </div>
            <ul class="k-cards-legend">
                {kept.map((part, index) => (
                    <li key={index}>
                        <i style={{ background: colorOf(null, index) }} />
                        {part.label} · {percentOf(part.value, total)}
                    </li>
                ))}
            </ul>
        </div>
    );
}

/** The part `donut`: shares in a ring with a gap between them; the middle names the part under the finger. */
export function Donut({ donut }: { donut: DonutPart }) {
    const [at, setAt] = useState<number | null>(null);
    const parts = (Array.isArray(donut.parts) ? (donut.parts as unknown[]) : []).slice(0, 6).map((part, index) => {
        const one = isObject(part) ? part : {};
        const value = typeof one.value === 'number' && Number.isFinite(one.value) && one.value > 0 ? one.value : 0;
        return { label: typeof one.label === 'string' ? one.label : '', value, color: colorOf(one.tone, index) };
    });
    const total = parts.reduce((sum, part) => sum + part.value, 0);
    if (total <= 0) return null;
    const radius = 42;
    const around = 2 * Math.PI * radius;
    // A 2 px gap of the card's ground between neighbours (the ring is ~112 px across 100 units); none for one part.
    const gap = parts.filter((part) => part.value > 0).length > 1 ? 1.8 : 0;
    let start = 0;
    const value = typeof donut.value === 'string' ? donut.value : '';
    const text = typeof donut.text === 'string' ? donut.text : '';
    const pointed = at != null ? parts[at] : null;
    const big = pointed ? percentOf(pointed.value, total) : value;
    const small = pointed ? pointed.label : text;
    return (
        <div class="k-cards-donut">
            <div
                class="k-cards-donut-ring"
                role="img"
                aria-label={[value, text, ...parts.map((part) => `${part.label} ${percentOf(part.value, total)}`)].filter(Boolean).join(', ')}
                onPointerLeave={() => setAt(null)}
            >
                <svg viewBox="0 0 100 100" aria-hidden="true">
                    {parts.map((part, index) => {
                        const length = (part.value / total) * around;
                        const from = start;
                        start += length;
                        if (part.value <= 0) return null;
                        const dash = Math.max(0.6, length - gap);
                        return (
                            <circle
                                key={index}
                                class={`k-cards-donut-part${at != null && at !== index ? ' is-dim' : ''}`}
                                cx="50"
                                cy="50"
                                r={radius}
                                style={{ stroke: part.color }}
                                stroke-dasharray={`${dash} ${around - dash}`}
                                stroke-dashoffset={-from - gap / 2}
                                transform="rotate(-90 50 50)"
                                onPointerEnter={() => setAt(index)}
                                onPointerDown={() => setAt(index)}
                            />
                        );
                    })}
                </svg>
                {(big || small) && (
                    <span class="k-cards-donut-mid">
                        {big && <b class={big.length > 9 ? 'is-long' : big.length > 5 ? 'is-mid' : undefined}>{big}</b>}
                        {small && <span>{small}</span>}
                    </span>
                )}
            </div>
            <ul class="k-cards-legend k-cards-donut-legend">
                {parts.map((part, index) => (
                    <li key={index} class={at != null && at !== index ? 'is-dim' : undefined} onPointerEnter={() => setAt(index)} onPointerLeave={() => setAt(null)}>
                        <i style={{ background: part.color }} />
                        <span>{part.label}</span>
                        <b>{percentOf(part.value, total)}</b>
                    </li>
                ))}
            </ul>
        </div>
    );
}

/** A row's or an entry's time: ISO is «14:05» today or «12 нояб.», anything else as it is. */
export function timeWord(time: string): string {
    const at = Date.parse(time);
    if (!Number.isFinite(at) || !/\d{4}-\d{2}-\d{2}/.test(time)) return time;
    const date = new Date(at);
    const today = new Date();
    return date.toDateString() === today.toDateString()
        ? date.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })
        : date.toLocaleDateString(locale(), { day: 'numeric', month: 'short' });
}

function Delta({ delta }: { delta: { text: string; tone?: Tone } }) {
    return (
        <span class="k-cards-delta" data-tone={delta.tone ?? 'flat'}>
            {delta.tone === 'up' ? '▲ ' : delta.tone === 'down' ? '▼ ' : ''}
            {delta.text}
        </span>
    );
}

/** A name's initial and its colour of the palette: the same colour for the same name, in any script. */
function initialOf(name: string): { letter: string; background: string } {
    // The first letter or digit of any script: a name may begin with a quote, a bracket or a mark (the hand check of
    // 12.12: «Гекс» drew «).
    const letter = Array.from(name.trim()).find((char) => /[\p{L}\p{N}]/u.test(char))?.toLocaleUpperCase(locale()) ?? '·';
    let hash = 0;
    for (const char of name.trim()) hash = (hash * 31 + (char.codePointAt(0) ?? 0)) % 1_000_003;
    return { letter, background: colorOf(null, hash % 6) };
}

/** A round initial of who: the first letter on a colour of the palette, the same colour for the same name. */
function Who({ name, size }: { name: string; size: 'sm' | 'md' }) {
    const { letter, background } = initialOf(name);
    return (
        <span class={`k-cards-who is-${size}`} style={{ background }} aria-hidden="true">
            {letter}
        </span>
    );
}

/**
 * The part `rows`. A row's own `tap` makes its text a button; its actions (up to two) or its switch are buttons of their
 * own beside it, never inside it.
 */
export function Rows({ rows, tap, busy }: { rows: RowPart[]; tap: Tap; busy: boolean }) {
    return (
        <ul class="k-cards-rows">
            {rows.map((row, index) => {
                if (!isObject(row)) return null;
                const actions = Array.isArray(row.actions) ? row.actions.filter((action) => isObject(action) && typeof action.tap === 'string').slice(0, 2) : [];
                const toggle = actions.length === 0 && isObject(row.toggle) && typeof row.toggle.tap === 'string' ? row.toggle : null;
                const text = typeof row.text === 'string' ? row.text : '';
                const body: ComponentChildren = (
                    <>
                        {typeof row.who === 'string' && row.who.trim() && <Who name={row.who} size="sm" />}
                        {row.mark && <span class="k-cards-mark" data-mark={row.mark} aria-hidden="true" />}
                        <span class="k-cards-row-text">
                            {text}
                            {row.time && <span class="k-cards-row-time"> · {timeWord(row.time)}</span>}
                        </span>
                        {row.delta && <Delta delta={row.delta} />}
                        {row.value && <span class="k-cards-row-value">{row.value}</span>}
                    </>
                );
                return (
                    <li key={index} class="k-cards-row">
                        {row.tap ? (
                            <button type="button" class="k-cards-row-tap" disabled={busy} onClick={() => tap(row.tap!, row.with ?? {})}>
                                {body}
                            </button>
                        ) : (
                            <span class="k-cards-row-body">{body}</span>
                        )}
                        {actions.length > 0 && (
                            <span class="k-cards-row-acts">
                                {actions.map((action, at) => (
                                    <Button
                                        key={at}
                                        size="sm"
                                        kind={action.tone === 'main' ? 'dark' : 'plain'}
                                        class={`k-cards-act${action.tone === 'danger' ? ' is-danger' : ''}`}
                                        disabled={busy}
                                        aria-label={text ? `${action.text}: ${text}` : undefined}
                                        onClick={() => tap(action.tap, action.with ?? {})}
                                    >
                                        {action.text}
                                    </Button>
                                ))}
                            </span>
                        )}
                        {toggle && (
                            <Toggle
                                checked={!!toggle.on}
                                label={text || tr.cards.switchLabel}
                                disabled={busy}
                                onChange={(on) => tap(toggle.tap, { ...(isObject(toggle.with) ? toggle.with : {}), on })}
                            />
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

const hasPicture = (picture: unknown): picture is PictureRef => isObject(picture) && (typeof picture.name === 'string' || typeof picture.address === 'string');

/** The part `feed`: who and when, the text, a small picture on the right, a count; a `tap` makes the entry a button. */
export function Feed({ feed, tap, busy }: { feed: FeedEntry[]; tap: Tap; busy: boolean }) {
    const { Thumb } = useContext(CardMediaContext);
    return (
        <ul class="k-cards-feed" aria-label={tr.cards.feedLabel}>
            {feed.map((entry, index) => {
                if (!isObject(entry)) return null;
                const who = typeof entry.who === 'string' ? entry.who : '';
                const count = typeof entry.count === 'number' && Number.isInteger(entry.count) && entry.count >= 0 ? entry.count : null;
                const body: ComponentChildren = (
                    <>
                        <Who name={who} size="md" />
                        <span class="k-cards-feed-main">
                            <span class="k-cards-feed-meta">
                                <b>{who}</b>
                                {entry.time && <span> · {timeWord(entry.time)}</span>}
                                {count != null && <span class="k-cards-count">{shown(count)}</span>}
                            </span>
                            {entry.text && <span class="k-cards-feed-text">{entry.text}</span>}
                        </span>
                        {Thumb && hasPicture(entry.picture) && <Thumb picture={entry.picture} size={160} class="k-cards-feed-pic" />}
                    </>
                );
                return (
                    <li key={index} class="k-cards-feed-entry">
                        {entry.tap ? (
                            <button type="button" class="k-cards-feed-body is-tap" disabled={busy} onClick={() => tap(entry.tap!, entry.with ?? {})}>
                                {body}
                            </button>
                        ) : (
                            <div class="k-cards-feed-body">{body}</div>
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

/** The site of a thing's link as people read it: «kinopoisk.ru». None for anything but `https://`: it is not shown. */
function siteOf(link: string | undefined): string | null {
    if (!link) return null;
    try {
        const url = new URL(link);
        return url.protocol === 'https:' && url.hostname ? url.hostname.replace(/^www\./, '') : null;
    } catch {
        return null;
    }
}

/** The longest value that leaves a title its width in a narrow card: «89 900 ₽», «8,1». */
const SHORT_VALUE = 10;

/**
 * The part `items`: a row a thing, its picture on the left, the title with its line, its bar and the site of its link
 * under it, the value and up to two buttons on the right. The link opens in the person's own browser (a new window:
 * the Mac app hands it to the system's browser); a button calls the card's function as any button does.
 */
function Items({ items, tap, busy }: { items: ItemPart[]; tap: Tap; busy: boolean }) {
    const { Thumb } = useContext(CardMediaContext);
    // A thing with no picture gets its site's icon, small, when the gateway found one; else, in a list where others
    // have a picture, its initial on a colour, so the list stays one column of pictures (the hand check of 11.12: cards
    // came plain unless the person asked). A list with none stays words.
    const pictured = items.some((item) => isObject(item) && (hasPicture(item.picture) || hasPicture(item.mark)));
    return (
        <ul class="k-cards-items" aria-label={tr.cards.thingsLabel}>
            {items.map((item, index) => {
                if (!isObject(item)) return null;
                const site = siteOf(item.link);
                const buttons = (Array.isArray(item.buttons) && item.buttons.length > 0 ? item.buttons : item.button ? [item.button] : [])
                    .filter((button) => isObject(button) && typeof button.tap === 'string')
                    .slice(0, 2);
                const done = typeof item.progress === 'number' && Number.isFinite(item.progress) ? Math.round(Math.min(1, Math.max(0, item.progress)) * 100) : null;
                const picked = item.picked === true;
                // In a narrow card buttons and long words go under the title; a price or a rating stays beside it.
                const under = buttons.length > 0 || String(item.value ?? '').length > SHORT_VALUE;
                return (
                    <li key={index} class={`k-cards-item${picked ? ' is-picked' : ''}${under ? ' is-under' : ''}`} aria-current={picked ? 'true' : undefined}>
                        {hasPicture(item.picture) ? (
                            Thumb ? (
                                <Thumb picture={item.picture} size={160} class="k-cards-item-pic" />
                            ) : (
                                <span class="k-cards-item-pic" />
                            )
                        ) : hasPicture(item.mark) && Thumb ? (
                            <Thumb picture={item.mark} size={96} class="k-cards-item-pic is-mark" />
                        ) : (
                            pictured && <ItemInitial title={item.title} />
                        )}
                        <span class="k-cards-item-main">
                            <span class="k-cards-item-title">
                                {item.title}
                                {picked && <span class="k-cards-picked">{tr.cards.picked}</span>}
                            </span>
                            {item.sub && <span class="k-cards-item-sub">{item.sub}</span>}
                            {done != null && (
                                <span class="k-cards-item-bar" role="progressbar" aria-label={item.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={done}>
                                    <i class={done >= 100 ? 'is-done' : undefined} style={{ '--k-share': String(done / 100) }} />
                                </span>
                            )}
                            {site && (
                                <a class="k-cards-item-site" href={item.link} target="_blank" rel="noopener noreferrer" title={item.link}>
                                    <span>{site}</span>
                                    <KExternal size={12} />
                                </a>
                            )}
                        </span>
                        {(item.value || buttons.length > 0) && (
                            <span class="k-cards-item-end">
                                {item.value && <span class="k-cards-item-value">{item.value}</span>}
                                {buttons.length > 0 && (
                                    <span class="k-cards-item-buttons">
                                        {buttons.map((button, at) => (
                                            <Button key={at} size="sm" disabled={busy} onClick={() => tap(button.tap, button.with ?? {})}>
                                                <span class="k-cards-item-button">{button.text}</span>
                                            </Button>
                                        ))}
                                    </span>
                                )}
                            </span>
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

/** A thing's initial in the place of its picture. */
function ItemInitial({ title }: { title: string }) {
    const { letter, background } = initialOf(typeof title === 'string' ? title : '');
    return (
        <span class="k-cards-item-pic is-initial" style={{ background }} aria-hidden="true">
            {letter}
        </span>
    );
}

/**
 * Whether a table is wider than its place: the wrap's own width, measured, in whatever place the card stands — a
 * project's talk at 390 wide as well as the kit page's «Узкое окно» (the hand check of 11.12, finding 32).
 */
function useWiderThanPlace(): [{ current: HTMLDivElement | null }, boolean] {
    const ref = useRef<HTMLDivElement>(null);
    const [over, setOver] = useState(false);
    useLayoutEffect(() => {
        const wrap = ref.current;
        const table = wrap?.firstElementChild;
        if (!wrap || !table) return;
        const measure = () => setOver(table.scrollWidth > wrap.clientWidth + 1);
        measure();
        if (typeof ResizeObserver !== 'function') return;
        const observer = new ResizeObserver(measure);
        observer.observe(wrap);
        observer.observe(table);
        return () => observer.disconnect();
    }, []);
    return [ref, over];
}

/**
 * The part `table`: heads over rows of short cells, the picked row ringed with «выбрано». Wider than its place, it
 * scrolls sideways and its first column — the names — stays (`is-over`).
 */
function Table({ table }: { table: TablePart }) {
    const head = Array.isArray(table.head) ? table.head.slice(0, 6).map(String) : [];
    const rows = (Array.isArray(table.rows) ? table.rows : []).slice(0, 12).filter(Array.isArray);
    const [wrap, over] = useWiderThanPlace();
    if (head.length === 0) return null;
    return (
        <div ref={wrap} class={`k-cards-table-wrap${over ? ' is-over' : ''}`} tabIndex={0} role="region" aria-label={tr.cards.tableLabel}>
            <table class="k-cards-table">
                <thead>
                    <tr>
                        {head.map((cell, at) => (
                            <th key={at} scope="col">
                                {cell}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {rows.map((row, index) => {
                        const picked = table.picked === index;
                        return (
                            <tr key={index} class={picked ? 'is-picked' : undefined} aria-current={picked ? 'true' : undefined}>
                                {head.map((_, at) =>
                                    at === 0 ? (
                                        <th key={at} scope="row">
                                            {String(row[at] ?? '')}
                                            {picked && <span class="k-cards-picked">{tr.cards.picked}</span>}
                                        </th>
                                    ) : (
                                        <td key={at}>{String(row[at] ?? '')}</td>
                                    ),
                                )}
                            </tr>
                        );
                    })}
                </tbody>
            </table>
        </div>
    );
}

function Field({ input, tap, busy }: { input: NonNullable<CardData['input']>; tap: Tap; busy: boolean }) {
    const [text, setText] = useState('');
    const send = (): void => {
        const value = text.trim();
        if (!value) return;
        tap(input.submit, { text: value });
        setText('');
    };
    return (
        <form
            class="k-cards-input"
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
        >
            <Input
                value={text}
                placeholder={input.placeholder ?? ''}
                maxLength={Math.min(input.max ?? 500, 2000)}
                aria-label={input.placeholder ?? tr.cards.fieldLabel}
                disabled={busy}
                onInput={(event) => setText((event.target as HTMLInputElement).value)}
            />
            <Button kind="dark" type="submit" disabled={busy || !text.trim()}>
                {tr.cards.send}
            </Button>
        </form>
    );
}

// ─── The inline size (docs/plans/landing-chat-tasks.md, §4.2) ───────────────────────────────────────────────────────

/** «и ещё N» after the part of a list an inline card shows. */
function More({ count }: { count: number }) {
    return count > 0 ? <p class="k-cards-in-more">{tr.cards.andMore(count)}</p> : null;
}

/** A change in its tone, words only: «▲ +2,4 % за день». */
function InlineDelta({ delta }: { delta: { text: string; tone?: Tone } }) {
    return (
        <span class="k-cards-in-delta" data-tone={delta.tone ?? 'flat'}>
            {delta.tone === 'up' ? '▲ ' : delta.tone === 'down' ? '▼ ' : ''}
            {delta.text}
        </span>
    );
}

/** A small line, 110 × 28 at the right of the number; the whole row, a little taller, when it stands alone. */
function Spark({ points, tone, wide }: { points: number[]; tone?: Tone; wide: boolean }) {
    const min = Math.min(...points);
    const max = Math.max(...points);
    const span = max - min || 1;
    const path = points.map((value, index) => `${index === 0 ? 'M' : 'L'}${((index / (points.length - 1)) * 100).toFixed(2)},${(6 + (1 - (value - min) / span) * 88).toFixed(2)}`).join(' ');
    return (
        <svg
            class={`k-cards-in-spark${wide ? ' is-wide' : ''}`}
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
            role="img"
            aria-label={tr.cards.lineLabel(shown(points[0]), shown(points[points.length - 1]), shown(min), shown(max))}
        >
            <path d={path} class="k-cards-in-stroke" style={{ stroke: colorOf(tone, 0) }} vector-effect="non-scaling-stroke" />
        </svg>
    );
}

/** Tiles in a row, three at most, then «и ещё N»: «Чт 16°». */
function InlineTiles({ tiles }: { tiles: NonNullable<CardData['tiles']> }) {
    const most = INLINE_MOST.tiles;
    return (
        <div class="k-cards-in-tiles">
            {tiles.slice(0, most).map((tile, index) => (
                <span key={index} class="k-cards-in-tile">
                    <span>{tile.label}</span>
                    <b>{tile.value}</b>
                </span>
            ))}
            {tiles.length > most && <span class="k-cards-in-more">{tr.cards.andMore(tiles.length - most)}</span>}
        </div>
    );
}

/** One row a ring: a green ring of 40, the time left, the label. Three at most. */
function InlineRings({ rings }: { rings: NonNullable<CardData['rings']> }) {
    const setting = useContext(CardSettingContext);
    const still = useStill() && setting === 'chat';
    const kept = rings.slice(0, INLINE_MOST.rings);
    const ends = kept.map((ring) => Date.parse(ring.endsAt));
    const now = useCountdown(ends);
    const radius = 16;
    const around = 2 * Math.PI * radius;
    return (
        <div class="k-cards-in-rings">
            {kept.map((ring, index) => {
                const remaining = Number.isFinite(ends[index]) ? ends[index] - now : 0;
                const share = ringShare(ring, remaining, still);
                return (
                    <div key={index} class="k-cards-in-ring">
                        <svg viewBox="0 0 40 40" aria-hidden="true">
                            <circle class="k-cards-ring-track" cx="20" cy="20" r={radius} fill="none" stroke-width="4" />
                            <circle class="k-cards-ring-left" cx="20" cy="20" r={radius} fill="none" stroke-width="4" stroke-linecap="round" stroke-dasharray={`${around}`} stroke-dashoffset={`${around * (1 - share)}`} transform="rotate(-90 20 20)" />
                        </svg>
                        <span class="k-cards-in-two">
                            <b>{ringWords(remaining, ends[index], setting)}</b>
                            {ring.label && <span>{ring.label}</span>}
                        </span>
                    </div>
                );
            })}
            <More count={rings.length - kept.length} />
        </div>
    );
}

/** One row a clock, two at most. */
function InlineClocks({ clocks }: { clocks: NonNullable<CardData['clocks']> }) {
    const now = useNowEvery(20_000);
    const kept = clocks.slice(0, INLINE_MOST.clocks);
    return (
        <div class="k-cards-in-clocks">
            {kept.map((clock, index) => (
                <div key={index} class="k-cards-in-clock">
                    <b>{clockAt(now, clock.offset)}</b>
                    <span>{clock.label}</span>
                </div>
            ))}
            <More count={clocks.length - kept.length} />
        </div>
    );
}

/** A bar of 4, green, with its words. */
function InlineProgress({ progress }: { progress: NonNullable<CardData['progress']> }) {
    const share = Math.min(1, Math.max(0, Number(progress.value) || 0));
    return (
        <div class="k-cards-in-progress">
            <span class="k-cards-in-bar" role="progressbar" aria-label={progress.text ?? tr.cards.progress} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(share * 100)}>
                <i style={{ '--k-share': String(share) }} />
            </span>
            {progress.text && <span class="k-cards-in-words">{progress.text}</span>}
        </div>
    );
}

/** Things of a peek: two at most, a picture, the title, its line, the value; then «и ещё N». */
function InlineItems({ items }: { items: ItemPart[] }) {
    const { Thumb } = useContext(CardMediaContext);
    // The picked one first (docs/plans/projects-board.md, §8).
    const ordered = [...items.filter((item) => item.picked === true), ...items.filter((item) => item.picked !== true)];
    const kept = ordered.slice(0, PEEK_ITEMS);
    return (
        <>
            <ul class="k-cards-in-items" aria-label={tr.cards.thingsLabel}>
                {kept.map((item, index) => {
                    // A sheet's peek may name a picture by its address alone.
                    const picture: unknown = typeof item.picture === 'string' ? { address: item.picture } : item.picture;
                    return (
                        <li key={index} class={`k-cards-in-item${item.picked === true ? ' is-picked' : ''}`}>
                            {hasPicture(picture) && (Thumb ? <Thumb picture={picture} size={160} class="k-cards-in-pic" /> : <span class="k-cards-in-pic" />)}
                            <span class="k-cards-in-item-main">
                                <span class="k-cards-in-item-title">{item.title}</span>
                                {item.sub && <span class="k-cards-in-item-sub">{item.sub}</span>}
                            </span>
                            {item.value && <span class="k-cards-in-item-value">{item.value}</span>}
                        </li>
                    );
                })}
            </ul>
            <More count={items.length - kept.length} />
        </>
    );
}

const listOf = <T,>(value: unknown): T[] => (Array.isArray(value) ? (value.filter(isObject) as T[]) : []);

/**
 * The parts at the inline size: a number with its change and a small line in one row, tiles in a row, a row a ring or
 * a clock, up to three rows, a bar with its words, and in a peek up to two things. A list longer than the inline size
 * holds ends with «и ещё N». A part with no inline drawing is drawn as at the card's own size under them: the place
 * decides what stands inside an answer (places.ts), this drawing leaves nothing out.
 */
function InlineParts({ card, tap, busy, ink }: { card: CardData; tap: Tap; busy: boolean; ink?: 'light' | 'dark' | null }) {
    const setting = useContext(CardSettingContext);
    const line = numbers(card.line?.points).slice(0, 200);
    const head = !!(card.big || card.cap || card.delta);
    const tiles = listOf<NonNullable<CardData['tiles']>[number]>(card.tiles);
    const rings = listOf<NonNullable<CardData['rings']>[number]>(card.rings);
    const clocks = listOf<NonNullable<CardData['clocks']>[number]>(card.clocks);
    const rows = listOf<RowPart>(card.rows);
    const items = listOf<ItemPart>(card.items);
    const progress = isObject(card.progress) ? card.progress : null;
    const { big: _big, delta: _delta, cap: _cap, line: _line, tiles: _tiles, rings: _rings, clocks: _clocks, rows: _rows, items: _items, progress: _progress, empty: _empty, say: _say, look: _look, ...rest } = card;
    const others = drawable(rest);
    return (
        <div class={`k-cards is-inline${setting === 'chat' ? ' is-chat' : ''}${ink ? ` is-ink-${ink}` : ''}`}>
            {(head || line.length > 1) && (
                <div class="k-cards-in-head">
                    {card.big && <span class="k-cards-in-big">{card.big}</span>}
                    {card.cap && <span class="k-cards-in-cap">{card.cap}</span>}
                    {card.delta && <InlineDelta delta={card.delta} />}
                    {line.length > 1 && <Spark points={line} tone={card.line?.tone} wide={!card.big && !card.delta} />}
                </div>
            )}
            {tiles.length > 0 && <InlineTiles tiles={tiles} />}
            {rings.length > 0 && <InlineRings rings={rings} />}
            {clocks.length > 0 && <InlineClocks clocks={clocks} />}
            {rows.length > 0 && (
                <>
                    <Rows rows={rows.slice(0, INLINE_MOST.rows)} tap={tap} busy={busy} />
                    <More count={rows.length - INLINE_MOST.rows} />
                </>
            )}
            {progress && <InlineProgress progress={progress} />}
            {items.length > 0 && <InlineItems items={items} />}
            {others && <CardParts card={rest} tap={tap} busy={busy} ink={ink} />}
            {!drawable(card) && <p class="k-cards-in-more">{card.empty ?? tr.cards.nothingYet}</p>}
        </div>
    );
}

/**
 * The parts of a card, without its look: the place adds the paint (card.tsx) and its pictures (`CardMediaContext`).
 * `ink`, the words of a painted card: light or dark whatever the panel's theme. `density="inline"`, the inline size of
 * a card inside an answer and of a question's peek; none, the card's own size, the desk's.
 */
/**
 * The size of the desk's frame a card stands in (docs/plans/desk-widgets.md, stage 3): its parts by that size
 * (by-size.ts). None outside the desk's grid, in the chat and in a window: every part.
 */
export const CardSizeContext = createContext<CardSize | null>(null);

export function CardParts({
    card,
    tap,
    busy = false,
    ink,
    density,
    size: given,
}: {
    card: CardData;
    tap: Tap;
    busy?: boolean;
    ink?: 'light' | 'dark' | null;
    density?: 'inline';
    /** The desk's size to draw for; none, the frame's around it. */
    size?: CardSize | null;
}) {
    const media = useContext(CardMediaContext);
    const setting = useContext(CardSettingContext);
    const framed = useContext(CardSizeContext);
    const size = given === undefined ? framed : given;
    if (density === 'inline') return <InlineParts card={card} tap={tap} busy={busy} ink={ink} />;
    const line = numbers(card.line?.points).slice(0, 200);
    const bars = numbers(card.bars?.points).slice(0, 60);
    const rows = size ? ROWS[size] : undefined;
    // Each part as it is drawn, in the drawing order (by-size.ts, `PARTS`); one the card has not is nothing.
    const draw: Record<PartName, ComponentChildren> = {
        line: line.length > 1 && <Line points={line} area={card.line?.area} tone={card.line?.tone} />,
        bars: bars.length > 0 && <Bars points={bars} labels={card.bars?.labels} tone={card.bars?.tone} />,
        series: isObject(card.series) && <Series series={card.series} />,
        tiles: card.tiles && card.tiles.length > 0 && (
            <div class="k-cards-tiles">
                {card.tiles.slice(0, size === 'small' ? 4 : 8).map((tile, index) => (
                    <div key={index} class="k-cards-tile">
                        <span class="k-small">{tile.label}</span>
                        <b>{tile.value}</b>
                    </div>
                ))}
            </div>
        ),
        picture: media.Picture && (card.picture?.name || card.picture?.address) && <media.Picture picture={card.picture} />,
        model3d: media.Model && (card.model3d?.name || card.model3d?.address) && <media.Model part={card.model3d} />,
        clocks: card.clocks && card.clocks.length > 0 && <Clocks clocks={card.clocks.slice(0, size === 'small' ? 2 : 6)} />,
        rings: card.rings && card.rings.length > 0 && <Rings rings={card.rings.slice(0, size === 'small' ? 2 : 6)} />,
        shares: card.shares && <Shares parts={card.shares.parts ?? []} />,
        donut: isObject(card.donut) && <Donut donut={card.donut} />,
        rows: card.rows && card.rows.length > 0 && <Rows rows={card.rows.slice(0, rows ?? 50)} tap={tap} busy={busy} />,
        feed: Array.isArray(card.feed) && card.feed.length > 0 && <Feed feed={card.feed.slice(0, rows ?? 20)} tap={tap} busy={busy} />,
        items: card.items && card.items.length > 0 && <Items items={card.items.slice(0, rows ?? 10)} tap={tap} busy={busy} />,
        table: isObject(card.table) && <Table table={card.table} />,
        file: media.File && card.file?.address && <media.File file={card.file} />,
        progress: card.progress && (
            <div class="k-cards-progress">
                <Progress value={Math.min(1, Math.max(0, card.progress.value)) * 100} label={card.progress.text ?? tr.cards.progress} />
                {card.progress.text && <span class="k-small">{card.progress.text}</span>}
            </div>
        ),
        choice: card.choice && (
            <Chips>
                {card.choice.options.slice(0, 8).map((option) => (
                    <ChipButton key={option.id} selected={card.choice!.selected === option.id} disabled={busy} onClick={() => tap(card.choice!.tap, { id: option.id })}>
                        {option.text}
                    </ChipButton>
                ))}
            </Chips>
        ),
        toggle: card.toggle && (
            <div class="k-cards-toggle">
                <span>{card.toggle.text}</span>
                <Toggle checked={!!card.toggle.on} label={card.toggle.text} disabled={busy} onChange={(on) => tap(card.toggle!.tap, { on })} />
            </div>
        ),
        input: card.input && <Field input={card.input} tap={tap} busy={busy} />,
        buttons: card.buttons && card.buttons.length > 0 && (
            <CardActions>
                {card.buttons.slice(0, size === 'small' ? 2 : 4).map((button, index) => (
                    <Button key={index} kind={button.ink ? 'dark' : 'plain'} disabled={busy} onClick={() => tap(button.tap, button.with ?? {})}>
                        {button.text}
                    </Button>
                ))}
            </CardActions>
        ),
    };
    const head = (card.big || card.delta) && (
        <div class="k-cards-head">
            {card.big && <span class="k-cards-big">{card.big}</span>}
            {card.delta && <Delta delta={card.delta} />}
        </div>
    );
    const cap = card.cap && <p class="k-sub">{card.cap}</p>;
    const nothing = !drawable(card) && <p class="k-small">{card.empty ?? tr.cards.nothingYet}</p>;
    const present = DRAWN.filter((part) => !!draw[part]);
    const kind = `k-cards${setting === 'chat' ? ' is-chat' : ''}${ink ? ` is-ink-${ink}` : ''}${size ? ` is-${size}` : ''}`;
    const each = (parts: PartName[]) => parts.map((part) => <Fragment key={part}>{draw[part]}</Fragment>);
    if (!size)
        return (
            <div class={kind}>
                {head}
                {cap}
                {each(present)}
                {nothing}
            </div>
        );
    const shown = shownAt(present, !!(head || cap), size);
    // Wide: the second part beside the first; with one part, the head on the left and the part on the right.
    const beside = shown.beside.length > 0 ? shown.beside : size === 'wide' && (head || cap) ? shown.first : [];
    if (beside.length > 0)
        return (
            <div class={kind}>
                <div class="k-cards-pair">
                    <div class="k-cards-col">
                        {head}
                        {cap}
                        {shown.beside.length > 0 && each(shown.first)}
                    </div>
                    <div class="k-cards-col">{each(beside)}</div>
                </div>
                {nothing}
            </div>
        );
    return (
        <div class={kind}>
            {head}
            {cap}
            {each(shown.first)}
            {nothing}
        </div>
    );
}

const quiet: Tap = () => {};

/**
 * The window SDK's parts (`@duowave/panel-sdk`): `Parts` draws any card object, the named ones a single part under its
 * own name. A tap calls `onTap(fn, with)`; without it the buttons do nothing. The card's `look` is the widget frame's
 * paint, so a window draws without it. `density="inline"`: the inline size, as inside an answer.
 */
export function Parts({ card, onTap, busy, density }: { card: CardData; onTap?: Tap; busy?: boolean; density?: 'inline' }) {
    if (!isObject(card)) return null;
    const { look: _look, ...parts } = card;
    return <CardParts card={parts} tap={onTap ?? quiet} busy={!!busy} density={density} />;
}

export function SeriesPartView({ series, onTap, busy }: { series: SeriesPart; onTap?: Tap; busy?: boolean }) {
    return <CardParts card={{ series }} tap={onTap ?? quiet} busy={!!busy} />;
}

export function DonutPartView({ donut, onTap, busy }: { donut: DonutPart; onTap?: Tap; busy?: boolean }) {
    return <CardParts card={{ donut }} tap={onTap ?? quiet} busy={!!busy} />;
}

export function RowsPartView({ rows, onTap, busy }: { rows: RowPart[]; onTap?: Tap; busy?: boolean }) {
    return <CardParts card={{ rows: Array.isArray(rows) ? rows : [] }} tap={onTap ?? quiet} busy={!!busy} />;
}

export function FeedPartView({ feed, onTap, busy }: { feed: FeedEntry[]; onTap?: Tap; busy?: boolean }) {
    return <CardParts card={{ feed: Array.isArray(feed) ? feed : [] }} tap={onTap ?? quiet} busy={!!busy} />;
}

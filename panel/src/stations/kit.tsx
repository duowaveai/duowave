import { useEffect, useState } from 'preact/hooks';
import type { ComponentChildren } from 'preact';

import type { WallTime } from './clock';
import { tr } from '../i18n';
import { dots, segments } from './digits';
import type { Dial, StationStage } from './types';

// Общие детали рисунков колонок в координатах 240×200: свет Алисы (кольцо, ободок, полоса), передний дисплей
// (часы или восемь полосок голоса) и рамка рисунка с тенью. Модели (models.tsx) кладут их на снимок своего корпуса
// (photo.tsx); анимация у всех одна, поэтому дашборд показывает «слушает / думает / говорит» одинаково на любой модели.

export const round = (n: number): number => Math.round(n * 10) / 10;

/** Что колонка делает сейчас — словами (для подписи рисунка). */
export const stageWord = (stage: StationStage): string => tr.stations.stage[stage];

/** Смешать цвет с белым (k > 0) или чёрным (k < 0). */
export function shade(hex: string, k: number): string {
    const value = hex.replace('#', '');
    const channel = (at: number): number => {
        const base = parseInt(value.slice(at, at + 2), 16);
        const target = k > 0 ? 255 : 0;
        return Math.round(base + (target - base) * Math.abs(k));
    };
    return `#${[0, 2, 4].map((at) => channel(at).toString(16).padStart(2, '0')).join('')}`;
}

/** Насколько цвет светлый: на белом корпусе свет и цифры темнее, контур заметнее. */
export function luminance(hex: string): number {
    const value = hex.replace('#', '');
    const byte = (at: number): number => parseInt(value.slice(at, at + 2), 16);
    return (0.299 * byte(0) + 0.587 * byte(2) + 0.114 * byte(4)) / 255;
}

/** Эллипс путём: из него собираются кольца (два эллипса, правило evenodd) и ободки. */
export const ellipse = (cx: number, cy: number, rx: number, ry: number): string =>
    `M${round(cx - rx)} ${round(cy)}A${round(rx)} ${round(ry)} 0 1 0 ${round(cx + rx)} ${round(cy)}A${round(rx)} ${round(ry)} 0 1 0 ${round(cx - rx)} ${round(cy)}Z`;

/** Пользователь просил меньше движения: SMIL-анимации CSS-правило не гасит, поэтому их просто не рисуем. */
export function useReducedMotion(): boolean {
    const query = typeof window !== 'undefined' && window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : null;
    const [reduced, setReduced] = useState(query?.matches ?? false);
    useEffect(() => {
        if (!query) return;
        const update = (): void => setReduced(query.matches);
        query.addEventListener('change', update);
        return () => query.removeEventListener('change', update);
    }, []);
    return reduced;
}

/** Цвета Алисы: бирюза, синий, фиолетовый, сиреневый — так переливается свет настоящей колонки. */
const CYAN = '#3EE4FF',
    BLUE = '#4A6BFF',
    VIOLET = '#9457FF',
    ORCHID = '#D65CFF';

/**
 * Колесо цветов для каждого состояния. Первый цвет — того, кто отвечает (свой шлюз, Яндекс, агент): он остаётся в
 * переливе, чтобы и в движении было видно, чей ответ. Думая, колонка добавляет фиолетового, как настоящая.
 */
function wheelOf(stage: StationStage, ring: string): string[] {
    if (stage === 'think') return [ring, VIOLET, BLUE, ORCHID, VIOLET, CYAN];
    if (stage === 'listen') return [ring, CYAN, BLUE, ring, CYAN, VIOLET];
    return [ring, BLUE, ring, CYAN, ring, VIOLET];
}

const TURN: Record<StationStage, string> = { idle: '0s', listen: '2.6s', think: '1.3s', speak: '4.2s' };
const HALO_TURN: Record<StationStage, string> = { idle: '14s', listen: '3.4s', think: '1.8s', speak: '5s' };

/** Цвета ореола: те же, что у света, — и в покое, чтобы свечение было разноцветным, а не одного цвета. */
function haloOf(stage: StationStage, ring: string): string[] {
    if (stage === 'idle') return [ring, CYAN, BLUE, VIOLET, ORCHID];
    return wheelOf(stage, ring);
}

function wedge(cx: number, cy: number, r: number, from: number, to: number): string {
    const a = (from * Math.PI) / 180,
        b = (to * Math.PI) / 180;
    return `M${cx} ${cy}L${round(cx + r * Math.cos(a))} ${round(cy + r * Math.sin(a))}A${r} ${r} 0 0 1 ${round(cx + r * Math.cos(b))} ${round(cy + r * Math.sin(b))}Z`;
}

/** Вращающееся размытое колесо цветов — conic-gradient, которого в SVG нет. */
function Wheel({ cx, cy, r, colors, turn, reverse, reduced, blur }: { cx: number; cy: number; r: number; colors: string[]; turn: string; reverse?: boolean; reduced: boolean; blur?: string }) {
    const step = 360 / colors.length;
    return (
        <g filter={blur}>
            <g>
                {colors.map((color, index) => (
                    <path key={index} d={wedge(cx, cy, r, index * step - 0.5, (index + 1) * step + 0.5)} style={{ fill: color }} />
                ))}
                {!reduced && (
                    <animateTransform
                        attributeName="transform"
                        type="rotate"
                        from={`${reverse ? 360 : 0} ${cx} ${cy}`}
                        to={`${reverse ? 0 : 360} ${cx} ${cy}`}
                        dur={turn}
                        repeatCount="indefinite"
                    />
                )}
            </g>
        </g>
    );
}

/** Где светится модель: область света (путь, правило evenodd), его центр, ореол и — у кольца — серединка. */
export interface LightSpot {
    /** Сама светящаяся область: кольцо, ободок вокруг крышки, полоса. */
    region: string;
    cx: number;
    cy: number;
    /** Радиус колеса цветов: покрывает область с запасом. */
    r: number;
    /** Ореол вокруг небольшого света; без него светится сама область: у ободка середина тёмная. */
    halo?: { rx: number; ry: number };
    /** Серединка кольца: думая, в ней кружатся цвета. */
    core?: string;
}

/** Свет Алисы на модели: ждёт — ровный цвет отвечающего и дышит; слушает, думает, говорит — переливается. */
export function Light({ spot, ring, stage, offline, uid, reduced }: { spot: LightSpot; ring: string; stage: StationStage; offline?: boolean; uid: string; reduced: boolean }) {
    const id = (name: string): string => `stl-${name}-${uid}`;
    const url = (name: string): string => `url(#${id(name)})`;
    const { cx, cy, r } = spot;
    if (offline) {
        return <path d={spot.region} fill-rule="evenodd" fill="#9AA3AD" opacity="0.45" />;
    }
    const active = stage !== 'idle';
    const haloClass = stage === 'idle' ? 'st2-anim st2-breathe' : stage === 'speak' ? 'st2-anim st2-pulse' : stage === 'listen' ? 'st2-anim st2-shimmer' : 'st2-anim st2-glow';
    return (
        <g>
            <defs>
                <clipPath id={id('region')}>
                    <path d={spot.region} clip-rule="evenodd" />
                </clipPath>
                {spot.core && (
                    <clipPath id={id('core')}>
                        <path d={spot.core} />
                    </clipPath>
                )}
                <filter id={id('halo')} x="-100%" y="-100%" width="300%" height="300%">
                    <feGaussianBlur stdDeviation={spot.halo ? Math.max(3, spot.halo.ry * 0.5) : 4} />
                </filter>
                <filter id={id('mix')} x="-30%" y="-30%" width="160%" height="160%">
                    <feGaussianBlur stdDeviation={Math.max(1.2, r * 0.16)} />
                </filter>
            </defs>
            {/*
              Ореол — размытое колесо цветов Алисы, сплюснутое в эллипс света. Цвет того, кто отвечает, — один из его
              цветов: видно, чей ответ, но свечение не однотонное. Ждёт — колесо еле поворачивается, в работе — быстрее.
            */}
            <g class={haloClass}>
                {spot.halo ? (
                    <g filter={url('halo')} opacity={active ? 0.75 : 0.45}>
                        <g transform={`translate(${round(cx)} ${round(cy)}) scale(1 ${round((spot.halo.ry / spot.halo.rx) * 1000) / 1000})`}>
                            <Wheel cx={0} cy={0} r={spot.halo.rx * 0.8} colors={haloOf(stage, ring)} turn={HALO_TURN[stage]} reduced={reduced} />
                        </g>
                    </g>
                ) : (
                    <g filter={url('halo')}>
                        <g clip-path={url('region')}>
                            <Wheel cx={cx} cy={cy} r={r} colors={haloOf(stage, ring)} turn={HALO_TURN[stage]} reduced={reduced} />
                        </g>
                    </g>
                )}
            </g>
            {active ? (
                <>
                    <g clip-path={url('region')} class={stage === 'listen' ? 'st2-anim st2-shimmer' : stage === 'speak' ? 'st2-anim st2-pulse' : undefined}>
                        <rect x={cx - r} y={cy - r} width={r * 2} height={r * 2} style={{ fill: ring }} />
                        <Wheel cx={cx} cy={cy} r={r} colors={wheelOf(stage, ring)} turn={TURN[stage]} reduced={reduced} blur={url('mix')} />
                        <path d={spot.region} fill-rule="evenodd" fill="#FFFFFF" opacity="0.18" />
                    </g>
                    {stage === 'think' && spot.core && (
                        <g clip-path={url('core')}>
                            <Wheel cx={cx} cy={cy} r={r} colors={[ORCHID, CYAN, VIOLET, BLUE, ring]} turn="1.9s" reverse reduced={reduced} blur={url('mix')} />
                            <path d={spot.core} fill="#FFFFFF" opacity="0.12" />
                        </g>
                    )}
                </>
            ) : (
                <g class="st2-anim st2-breathe">
                    <path d={spot.region} fill-rule="evenodd" style={{ fill: ring }} />
                    <path d={spot.region} fill-rule="evenodd" fill="#FFFFFF" opacity="0.22" />
                </g>
            )}
        </g>
    );
}

/** Кольцо света по центру крышки: внешний и внутренний эллипс, серединка — внутренний. */
export function ringSpot(cx: number, cy: number, rx: number, ry: number, thickness = 0.32, halo = 1.7): LightSpot {
    const inner = 1 - thickness;
    return {
        region: `${ellipse(cx, cy, rx, ry)}${ellipse(cx, cy, rx * inner, ry * inner)}`,
        core: ellipse(cx, cy, rx * inner, ry * inner),
        cx,
        cy,
        r: rx * 1.15,
        halo: { rx: rx * halo, ry: ry * halo },
    };
}

/** How a model shows the time: digits of seven segments, a matrix of dots, or type on a screen. Sizes in millimetres. */
export type ClockFace = { kind: 'segments'; w: number; h: number; pen: number; gap: number; colon: number } | { kind: 'dots'; pitch: number } | { kind: 'screen'; size: number };

/** The matrix for a sign that stands `x` millimetres from the middle of the display: a round front turns it with itself. */
function standing(dial: Dial, x: number): string {
    const at = (powers: Array<[number, number]>, axis: 0 | 1): number => powers.reduce((sum, one, power) => sum + one[axis] * x ** power, 0);
    const slope = (axis: 0 | 1): number => dial.a.slice(1).reduce((sum, one, power) => sum + one[axis] * (power + 1) * x ** power, 0);
    return `matrix(${[slope(0), slope(1), -at(dial.b, 0), -at(dial.b, 1), at(dial.a, 0), at(dial.a, 1)].map((n) => Math.round(n * 1000) / 1000).join(' ')})`;
}

/** Свет дисплея: белые светодиоды; на светлой ткани вокруг них тень, иначе белое на белом не прочесть. */
const LED = '#F4FBFF';
const LED_GLOW = '#BFD8FF';
const LED_SHADE = '#23262E';

/** Восемь полосок дисплея; вторые от краёв на настоящей колонке не загораются — здесь тоже. */
const BARS = [0, 1, 2, 3, 4, 5, 6, 7];
const QUIET = new Set([1, 6]);
const BAR = { step: 6.1, w: 5.8, h: 3.1 };

/**
 * Дисплей на фасаде. Ждёт и думает — часы. Слушает — полоски загораются от краёв к центру, как волна внутрь;
 * говорит — от центра наружу, как звук из колонки. Знаки стоят в миллиметрах на самом корпусе (`dial`).
 */
export function FrontDisplay({ face, dial, time, stage, ring, glow, pale, offline }: { face: ClockFace; dial: Dial; time: WallTime; stage: StationStage; ring: string; glow: string; pale: boolean; offline?: boolean }) {
    if (!offline && (stage === 'listen' || stage === 'speak')) {
        // A screen is wider than a display behind cloth: the same bars, larger.
        const k = face.kind === 'screen' ? face.size / 14 : 1;
        const bar = (grow: number) => <rect x={round((-BAR.w / 2 - grow) * k)} y={round((-BAR.h / 2 - grow) * k)} width={round((BAR.w + 2 * grow) * k)} height={round((BAR.h + 2 * grow) * k)} rx={round((BAR.h / 2 + grow) * k)} />;
        return (
            <g>
                {BARS.map((index) => {
                    const place = standing(dial, (index - 3.5) * BAR.step * k);
                    if (QUIET.has(index)) return <g key={index} transform={place} fill={LED} opacity="0.08">{bar(0)}</g>;
                    const fromEdge = Math.min(index, 7 - index);
                    const delay = stage === 'listen' ? fromEdge * 0.13 : (3 - fromEdge) * 0.13;
                    return (
                        <g key={index} class="st2-anim st2-bar" style={{ animationDelay: `${delay}s`, animationDuration: stage === 'listen' ? '1.05s' : '0.8s' }}>
                            <g filter={glow} opacity="0.9">
                                <g transform={place} style={{ fill: ring }}>{bar(0.6)}</g>
                            </g>
                            <g transform={place} fill={LED}>{bar(0)}</g>
                        </g>
                    );
                })}
            </g>
        );
    }
    const text = `${String(time.hours).padStart(2, '0')}:${String(time.minutes).padStart(2, '0')}`;
    const dim = stage === 'think' && !offline ? 0.55 : 1;
    if (face.kind === 'screen') {
        return (
            <text transform={standing(dial, 0)} y={face.size * 0.36} text-anchor="middle" font-size={face.size} opacity={dim} class="st2-screen-time">
                {text}
            </text>
        );
    }
    // С ведущим нулём, как на самой колонке: 09:20, 00:15.
    const digits = [...text.replace(':', '')];
    let signs;
    let colon;
    if (face.kind === 'segments') {
        const { w, h, pen, gap } = face;
        const near = (face.colon + w) / 2;
        signs = digits.map((char, index) => <path key={index} transform={standing(dial, [-near - w - gap, -near, near, near + w + gap][index])} d={segments(char, w, h, pen)} />);
        colon = <path transform={standing(dial, 0)} d={`M0 ${round(-h * 0.2)}h0.01M0 ${round(h * 0.2)}h0.01`} />;
    } else {
        const { pitch } = face;
        const side = pitch * 0.8;
        const dot = (y: number): string => `M${round(-side / 2)} ${round(y * pitch - side / 2)}h${round(side)}v${round(side)}h${round(-side)}z`;
        signs = digits.map((char, index) => <path key={index} transform={standing(dial, [-7, -3, 3, 7][index] * pitch)} d={dots(char, pitch)} />);
        colon = <path transform={standing(dial, 0)} d={dot(-1) + dot(1)} />;
    }
    const pen = face.kind === 'segments' ? { fill: 'none', 'stroke-width': face.pen, 'stroke-linecap': 'round' as const } : { stroke: 'none' };
    const ink = (color: string) => (face.kind === 'segments' ? { ...pen, stroke: color } : { ...pen, fill: color });
    return (
        <g opacity={dim}>
            <g filter={glow} opacity={pale ? 1 : 0.8}>
                <g {...ink(pale ? LED_SHADE : LED_GLOW)}>{signs}</g>
            </g>
            <g {...ink(LED)}>
                {signs}
                <g class="st2-anim st2-blink">{colon}</g>
            </g>
        </g>
    );
}

/** Надпись времени для подписи рисунка. */
export const timeText = (time: WallTime): string => `${time.hours}:${String(time.minutes).padStart(2, '0')}`;

/** Общие для рисунка фильтры: тень под корпусом, свечение дисплея, свет на стене. Имена — через `id`. */
export function Defs({ id }: { id: (name: string) => string }) {
    return (
        <defs>
            <filter id={id('soft')} x="-30%" y="-90%" width="160%" height="280%">
                <feGaussianBlur stdDeviation="5" />
            </filter>
            <filter id={id('glow')} x="-40%" y="-90%" width="180%" height="280%">
                <feGaussianBlur stdDeviation="2" />
            </filter>
            <filter id={id('wide')} x="-50%" y="-50%" width="200%" height="200%">
                <feGaussianBlur stdDeviation="14" />
            </filter>
        </defs>
    );
}

/** Рамка рисунка: коробка 6:5, SVG 240×200. A photographed speaker (`body`) lies between what is `under` it and the drawing. */
export function Frame({ label, children, overlay, under, body, waiting }: { label: string; children: ComponentChildren; overlay?: ComponentChildren; under?: ComponentChildren; body?: ComponentChildren; waiting?: boolean }) {
    return (
        <div class={waiting ? 'st2-frame st2-waiting' : 'st2-frame'}>
            {under && (
                <svg aria-hidden="true" width="100%" height="100%" viewBox="0 0 240 200" class="st2-under">
                    {under}
                </svg>
            )}
            {body}
            <svg role="img" aria-label={label} width="100%" height="100%" viewBox="0 0 240 200">
                {children}
            </svg>
            {/* HTML over the drawing, in the frame's box (Deevi's mascot, stations/divi.tsx). */}
            {overlay}
        </div>
    );
}

/** Мягкая тень под колонкой: в светлой теме бледнее (переменная --station-shadow). */
export function Shadow({ rx, ry = 8, cx = 120, cy = 184, blur }: { rx: number; ry?: number; cx?: number; cy?: number; blur: string }) {
    return <ellipse cx={cx} cy={cy} rx={rx} ry={ry} fill="#000000" filter={blur} style={{ opacity: 'var(--station-shadow)' }} />;
}

import { useState } from 'preact/hooks';
import type { FunctionComponent, VNode } from 'preact';

import { tr } from '../i18n';
import { useUid } from '../kit/uid';
import { useWallTime } from './clock';
import { colorInfo } from './colors';
import { Defs, Frame, FrontDisplay, Light, luminance, shade, Shadow, stageWord, timeText, useReducedMotion, type ClockFace, type LightSpot } from './kit';
import { Body, isPainted } from './photo';
import { PICTURES } from './pictures';
import './stations.css';
import type { Dial, Picture, StationArtProps, StationGlyphProps } from './types';

// Вся линейка Станций. Корпус каждой модели — снимок её 3D-модели, покрашенный в цвет этой колонки (photo.tsx), поверх
// него живые свет, часы и голос (kit.tsx): их места измерены на той же модели (pictures.ts). Здесь — чем модели
// отличаются: какие у них часы, что ещё на них бывает, и их значки. Значок читается и на 18 пикселях: у каждой модели —
// свой силуэт (шайба, цилиндр, кирпич, куб, туба, планшет) и одна-две приметы (кольцо, крышка, ушко, часы).

/** A colour as one model wears it: green is emerald on one speaker and olive on another. */
export interface Tone {
    body: string;
    top: string;
}

interface Model {
    title: string;
    /** Цвет корпуса, если расцветка незнакома модели. */
    fallback: string;
    /** Часы на фасаде — у моделей, у которых они бывают. */
    face?: ClockFace;
    /** Может ли у модели быть наклейка: у Лайт 2 в коробке лежат наклейки-котики. */
    sticker?: boolean;
    /** Подсвечивает ли модель стену за собой. */
    wall?: boolean;
    glyph: (c: Tone) => VNode;
}

const VIOLET = '#9457FF';
/** Lighter than the real lid: on a dark page a black speaker is told by it. */
const DARK_LID = '#4A4F5A';

/**
 * Наклейка-котик на фасаде Лайт 2 (из коробки): мордочка с ушками, усами и носом. Глаза — сам дисплей: часы и полоски
 * светят сквозь наклейку, как на фото; у Лайт 2 без часов глаза нарисованы. Drawn flat, 2.19 units to a millimetre
 * around the display's middle at 120, 108, and bent with the front by the same curves as the time.
 */
function CatSticker({ dial, clock, body }: { dial: Dial; clock: boolean; body: string }) {
    const on = (x: number, y: number): string => {
        const mm = (x - 120) / 2.19;
        const at = (axis: 0 | 1): number => dial.a.reduce((sum, one, power) => sum + one[axis] * mm ** power, 0) + ((108 - y) / 2.19) * dial.b.reduce((sum, one, power) => sum + one[axis] * mm ** power, 0);
        return `${Math.round(at(0) * 10) / 10} ${Math.round(at(1) * 10) / 10}`;
    };
    const bent = (d: string): string => d.replace(/(\d+) (\d+)/g, (_, x: string, y: string) => on(Number(x), Number(y)));
    const ink = 'rgba(8, 16, 40, 0.8)';
    const eye = (x: number, y: number, size: number, fill: string) => {
        const [cx, cy] = on(x, y).split(' ');
        return <ellipse cx={cx} cy={cy} rx={size} ry={size * 1.12} fill={fill} />;
    };
    return (
        <g>
            <path
                d={bent('M64 152C57 132 55 113 61 97L70 69L95 84C109 80 131 80 145 84L170 69L179 97C185 113 183 132 176 152C150 160 90 160 64 152Z')}
                fill={shade(body, -0.45)}
                fill-opacity="0.55"
                stroke={ink}
                stroke-width="1.3"
                stroke-linejoin="round"
            />
            <path d={bent('M73 77L77 90L88 86Z M167 77L163 90L152 86Z')} fill="#F2D45C" />
            {!clock && (
                <>
                    {eye(100, 110, 7, ink)}
                    {eye(140, 110, 7, ink)}
                    {eye(102, 107, 2, '#FFFFFF')}
                    {eye(142, 107, 2, '#FFFFFF')}
                </>
            )}
            <path d={bent('M115 133L125 133L120 138Z')} fill="#F49AB8" />
            <g fill="none" stroke={ink} stroke-width="1.2" stroke-linecap="round">
                <path d={bent('M120 138C118 143 113 143 111 140M120 138C122 143 127 143 129 140')} />
                <path d={bent('M90 134L58 129M90 140L58 143M150 134L182 129M150 140L182 143')} />
            </g>
        </g>
    );
}

// ——— Модели ——————————————————————————————————————————————————————————————————————————————

const lite2: Model = {
    get title() {
        return tr.stations.modelTitle.lite2;
    },
    fallback: 'azure',
    face: { kind: 'segments', w: 9.2, h: 15.4, pen: 2.7, gap: 2.6, colon: 6.4 },
    sticker: true,
    glyph: (c) => (
        <>
            <path d="M3.5 8.5V17H24.5V8.5Z" fill={c.body} />
            <path d="M4.5 17V19A9.5 3 0 0 0 23.5 19V17Z" fill={c.body} opacity="0.75" />
            <ellipse cx="14" cy="17" rx="10.5" ry="3.2" fill={c.body} />
            <ellipse cx="14" cy="8.5" rx="10.5" ry="4" fill={c.top} />
            <ellipse cx="14" cy="8.5" rx="2" ry="0.9" fill={VIOLET} />
        </>
    ),
};

const lite1: Model = {
    get title() {
        return tr.stations.modelTitle.lite1;
    },
    fallback: 'lilac',
    glyph: (c) => (
        <>
            <path d="M3 9V15H25V9Z" fill={c.body} />
            <path d="M3.5 15V18A10.5 3.2 0 0 0 24.5 18V15Z" fill="#1E2024" />
            <ellipse cx="14" cy="15" rx="11" ry="3.2" fill={c.body} />
            <ellipse cx="14" cy="9" rx="11" ry="4" fill={c.top} />
            <circle cx="14" cy="9" r="1" fill="#FFFFFF" />
        </>
    ),
};

const mini1: Model = {
    get title() {
        return tr.stations.modelTitle.mini1;
    },
    fallback: 'graphite',
    glyph: (c) => (
        <>
            <path d="M2.5 10.5V16.5A11.5 3.6 0 0 0 25.5 16.5V10.5Z" fill={c.body} />
            <ellipse cx="14" cy="10.5" rx="11.5" ry="3.8" fill={luminance(c.body) > 0.68 ? '#FFFFFF' : DARK_LID} />
            <rect x="19.5" y="11.5" width="2.4" height="4.6" rx="0.6" fill={VIOLET} />
            <ellipse cx="14" cy="10.5" rx="2.6" ry="1" fill="none" stroke="#9AA3AD" stroke-width="0.8" />
        </>
    ),
};

const mini2: Model = {
    get title() {
        return tr.stations.modelTitle.mini2;
    },
    fallback: 'graphite',
    face: { kind: 'segments', w: 9.3, h: 17.2, pen: 2.6, gap: 2.8, colon: 8.6 },
    glyph: (c) => (
        <>
            <path d="M2.5 9V16.5A11.5 3.6 0 0 0 25.5 16.5V9Z" fill={c.body} />
            <ellipse cx="14" cy="9" rx="11.5" ry="3.8" fill={c.top} />
            <ellipse cx="14" cy="9" rx="2.4" ry="0.9" fill="none" stroke={VIOLET} stroke-width="0.9" />
            <rect x="19.5" y="10" width="2.4" height="5" rx="1" fill={c.top} />
        </>
    ),
};

const mini3: Model = {
    get title() {
        return tr.stations.modelTitle.mini3;
    },
    fallback: 'graphite',
    face: { kind: 'segments', w: 9.2, h: 18, pen: 2.6, gap: 3.2, colon: 12.4 },
    glyph: (c) => (
        <>
            <path d="M3 8.5V17A11 3.6 0 0 0 25 17V8.5Z" fill={c.body} />
            <ellipse cx="14" cy="8.5" rx="11" ry="4" fill={DARK_LID} />
            <ellipse cx="14" cy="8.5" rx="2.2" ry="0.9" fill="none" stroke={VIOLET} stroke-width="0.9" />
            <rect x="9" y="14.6" width="10" height="1.6" rx="0.8" fill="#FFFFFF" opacity="0.85" />
        </>
    ),
};

const mini3pro: Model = {
    get title() {
        return tr.stations.modelTitle.mini3pro;
    },
    fallback: 'graphite',
    face: { kind: 'segments', w: 9.6, h: 19, pen: 2.7, gap: 2.8, colon: 6.8 },
    glyph: (c) => (
        <>
            <path d="M4 8V18A10 3 0 0 0 24 18V8Z" fill={c.body} />
            <ellipse cx="14" cy="8" rx="10" ry="3.6" fill={DARK_LID} stroke={VIOLET} stroke-width="1.3" />
            <rect x="9.5" y="14.4" width="9" height="1.6" rx="0.8" fill="#FFFFFF" opacity="0.85" />
        </>
    ),
};

/** Высокие кирпичи (Станция, Макс): круглая шайба-кнопка на крышке и светящийся ободок вокруг неё. */
const towerGlyph = (clock: boolean) => (c: Tone) => (
    <>
        <path d="M21 4L24 2.5V19.5L21 21Z" fill={c.body} opacity="0.65" />
        <rect x="8" y="4" width="13" height="17" rx="1.2" fill={c.body} />
        <path d="M8 4L11 2.5H24L21 4Z" fill={c.top} />
        <ellipse cx="16" cy="3.3" rx="4.2" ry="1.3" fill="#14161A" stroke={VIOLET} stroke-width="1.1" />
        {clock && <rect x="11" y="12" width="7" height="1.6" rx="0.8" fill="#FFFFFF" opacity="0.85" />}
    </>
);

const station: Model = {
    get title() {
        return tr.stations.modelTitle.station;
    },
    fallback: 'graphite',
    glyph: towerGlyph(false),
};

const max: Model = {
    get title() {
        return tr.stations.modelTitle.max;
    },
    fallback: 'graphite',
    face: { kind: 'dots', pitch: 3.5 },
    glyph: towerGlyph(true),
};

const station2: Model = {
    get title() {
        return tr.stations.modelTitle.station2;
    },
    fallback: 'graphite',
    // Светится вся крышка, часов нет.
    glyph: (c) => (
        <>
            <path d="M19.5 4.5L22.5 3V19.5L19.5 21.5Z" fill={c.body} opacity="0.65" />
            <rect x="8" y="4.5" width="11.5" height="17" rx="1.6" fill={c.body} />
            <path d="M8 5L11 2.6H22.5L19.5 5Z" fill={VIOLET} />
        </>
    ),
};

const midi: Model = {
    get title() {
        return tr.stations.modelTitle.midi;
    },
    fallback: 'graphite',
    face: { kind: 'segments', w: 9.6, h: 19.5, pen: 3, gap: 3.6, colon: 8.2 },
    glyph: (c) => (
        <>
            <path d="M20.5 7L24 5V19L20.5 21Z" fill={c.body} opacity="0.65" />
            <rect x="5" y="7" width="15.5" height="14" rx="1.4" fill={c.body} />
            <path d="M5 7L8.5 5H24L20.5 7Z" fill={DARK_LID} />
            <circle cx="14.5" cy="6" r="1" fill={VIOLET} />
            <rect x="8.8" y="13" width="8" height="1.6" rx="0.8" fill="#FFFFFF" opacity="0.85" />
        </>
    ),
};

const duomax: Model = {
    get title() {
        return tr.stations.modelTitle.duomax;
    },
    fallback: 'graphite',
    face: { kind: 'screen', size: 44 },
    glyph: (c) => (
        <>
            <rect x="8" y="13" width="12" height="9" rx="2" fill={c.body} />
            <rect x="2" y="2" width="24" height="14" rx="1.6" fill="#0B0C0F" />
            <rect x="3.5" y="3.5" width="21" height="11" rx="0.8" fill="#8FA6C4" />
            <rect x="10" y="20.6" width="8" height="1" rx="0.5" fill={VIOLET} />
        </>
    ),
};

const station3: Model = {
    get title() {
        return tr.stations.modelTitle.station3;
    },
    fallback: 'graphite',
    face: { kind: 'dots', pitch: 3.1 },
    wall: true,
    glyph: (c) => (
        <>
            <ellipse cx="14" cy="12" rx="11" ry="9" fill={VIOLET} opacity="0.35" />
            <rect x="8.5" y="3.5" width="11" height="18" rx="2.4" fill={c.body} />
            <rect x="10.5" y="8" width="7" height="1.6" rx="0.8" fill="#FFFFFF" opacity="0.9" />
        </>
    ),
};

const street: Model = {
    get title() {
        return tr.stations.modelTitle.street;
    },
    fallback: 'orange',
    glyph: (c) => (
        <>
            <path d="M18 7C22.5 6.5 22.5 12 20.8 15.5" fill="none" stroke="#1D1F24" stroke-width="1.3" stroke-linecap="round" />
            <rect x="8.5" y="2" width="10" height="20" rx="2.6" fill={c.body} />
            <path d="M8.5 5.2V4.4A5 2.4 0 0 1 18.5 4.4V5.2Z" fill="#1D1F24" />
            <rect x="12" y="8" width="3" height="9.5" rx="1.5" fill="#1A1C21" />
            <circle cx="13.5" cy="12.7" r="0.9" fill={VIOLET} />
        </>
    ),
};

const bork: Model = {
    get title() {
        return tr.stations.modelTitle.bork;
    },
    fallback: 'white',
    face: { kind: 'screen', size: 24 },
    glyph: (c) => (
        <>
            <path d="M21.5 6L24.5 4.5V19.5L21.5 21Z" fill={c.body} opacity="0.7" />
            <rect x="6" y="6" width="15.5" height="15" rx="1.4" fill={c.body} stroke="rgba(0,0,0,0.25)" stroke-width="0.6" />
            <rect x="8" y="7.5" width="11.5" height="5" rx="1" fill="#121419" />
            <rect x="10" y="9.4" width="7" height="1.3" rx="0.6" fill="#FFFFFF" opacity="0.85" />
        </>
    ),
};

const ALL: Record<string, Model> = { lite2, lite1, mini1, mini2, mini3, mini3pro, station, max, station2, midi, duomax, station3, street, bork };

/** The colour as this model wears it, for its icon and for the samples to choose from. */
export function toneOf(family: string, color: string): Tone {
    const own = PICTURES[family]?.colors[color]?.split('/')[0];
    // Graphite stays the common one: a black speaker's own tone is lost on a dark page.
    if (!own || color === 'graphite') return colorInfo(color);
    const body = luminance(own) < 0.25 ? shade(own, 0.16) : `#${own}`;
    return { body, top: shade(body, 0.35) };
}

// ——— Сборка ——————————————————————————————————————————————————————————————————————————————

/** Свет Алисы на снимке: у кольца вокруг знака цвета кружатся и в серединке, у ободка и полосы её нет. */
function spotOf({ light, at: [cx, cy, rx, ry] }: Picture): LightSpot {
    const [edge, inside] = light;
    const small = rx < 20;
    return {
        region: edge + (inside ?? ''),
        core: small ? inside : undefined,
        cx,
        cy,
        r: rx * 1.15,
        halo: small ? { rx: Math.max(18, rx * 1.9), ry: Math.max(7, ry * 1.9) } : undefined,
    };
}

/** Где рисунок нажимается и где на нём свет (туда влетает персонаж «Минимала») — в координатах рамки 240×200. */
export interface StationPlaces {
    hit: { x: number; y: number; w: number; h: number; r: number };
    ring: { x: number; y: number };
}

function drawing(id: string, model: Model): { Art: FunctionComponent<StationArtProps>; Small: FunctionComponent<StationGlyphProps>; Glyph: FunctionComponent<StationGlyphProps> } & StationPlaces {
    const picture = PICTURES[id];
    const spot = spotOf(picture);
    const [x0, y0, x1, y1] = picture.box;
    const [footX, footY, footRx, footRy] = picture.foot;
    const Art = ({ skin, clock = true, sticker = false, ring, stage, offline, timeZone }: StationArtProps) => {
        const uid = useUid();
        const reduced = useReducedMotion();
        const time = useWallTime(timeZone);
        const color = skin && picture.colors[skin] ? skin : model.fallback;
        const [body, setBody] = useState<'waiting' | 'ready' | 'missing'>(() => (isPainted(picture, color) ? 'ready' : 'waiting'));
        const named = (name: string): string => `stm-${name}-${uid}`;
        const url = (name: string): string => `url(#${named(name)})`;
        const cloth = `#${picture.colors[color].split('/')[0]}`;
        const face = clock ? model.face : undefined;
        const showsTime = !!face && !(stage === 'listen' || stage === 'speak');
        const label = tr.stations.artLabel(model.title, showsTime ? timeText(time) : null, offline ? tr.stations.offline : stageWord(stage));
        const active = !offline && stage !== 'idle';
        // The picture did not come: the model's icon in its place, never an empty frame.
        if (body === 'missing') {
            return (
                <Frame label={label}>
                    <svg x={x0} y={y0} width={x1 - x0} height={y1 - y0} viewBox="0 0 28 24">
                        {model.glyph(toneOf(id, color))}
                    </svg>
                </Frame>
            );
        }
        return (
            <Frame
                label={label}
                waiting={body === 'waiting'}
                under={
                    <>
                        <Defs id={named} />
                        {model.wall && (
                            <g class={offline ? undefined : active ? 'st2-anim st2-shimmer' : 'st2-anim st2-breathe'}>
                                <ellipse cx="120" cy="96" rx="76" ry="70" filter={url('wide')} style={{ fill: offline ? '#9AA3AD' : ring, opacity: active ? 0.55 : 0.28 }} />
                            </g>
                        )}
                        <Shadow cx={footX} cy={footY + 5} rx={footRx * 1.06} ry={footRy} blur={url('soft')} />
                    </>
                }
                body={<Body picture={picture} color={color} onReady={() => setBody('ready')} onMissing={() => setBody('missing')} />}
            >
                {sticker && model.sticker && picture.dial && <CatSticker dial={picture.dial} clock={clock} body={cloth} />}
                <Light spot={spot} ring={ring} stage={stage} offline={offline} uid={uid} reduced={reduced} />
                {face && picture.dial && <FrontDisplay face={face} dial={picture.dial} time={time} stage={stage} ring={ring} glow={url('glow')} pale={luminance(cloth) > 0.62} offline={offline} />}
            </Frame>
        );
    };
    const Small = ({ color }: StationGlyphProps) => {
        const skin = color && picture.colors[color] ? color : model.fallback;
        const [missing, setMissing] = useState(false);
        if (missing) return <Glyph color={skin} size={22} />;
        return (
            <span class="st2-small" aria-hidden="true">
                <Body picture={picture} color={skin} onReady={() => undefined} onMissing={() => setMissing(true)} />
            </span>
        );
    };
    const Glyph = ({ color, size = 28 }: StationGlyphProps) => (
        <svg aria-hidden="true" width={size} height={Math.round((size * 24) / 28)} viewBox="0 0 28 24">
            {model.glyph(toneOf(id, color ?? model.fallback))}
        </svg>
    );
    return { Art, Small, Glyph, hit: { x: x0, y: y0, w: x1 - x0, h: y1 - y0, r: 24 }, ring: { x: spot.cx, y: spot.cy } };
}

/** Рисунок и значок каждого семейства по id шлюза (crates/duowave-base/src/core/stations/looks.rs). */
export const MODELS: Record<string, { title: string; Art: FunctionComponent<StationArtProps>; Small: FunctionComponent<StationGlyphProps>; Glyph: FunctionComponent<StationGlyphProps> } & StationPlaces> = Object.fromEntries(
    Object.entries(ALL).map(([id, model]) => [
        id,
        {
            get title() {
                return model.title;
            },
            ...drawing(id, model),
        },
    ]),
);

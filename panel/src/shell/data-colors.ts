// The colours of a card's data (docs/plans/widgets-apps.md, §1 «Kit 2», «Colours»): six series and three tones, made
// from the theme's three colours of a mode with Material Color Utilities (HCT: hue, chroma, tone).
// - Series 1 is the accent's own family. The next five come from fixed hue families, each turned a little toward the
//   accent (MCU's harmonize), and each is the one that stands furthest from the series before it, for normal eyes and
//   for colour-blind ones (OKLab distance, protanopia and deuteranopia simulated as Machado 2009): a chart's
//   neighbours never melt into one.
// - Every colour keeps 3:1 against the surfaces a card lies on (WCAG 1.4.11, marks). The tone moves away from the
//   surfaces toward the theme's text: a light theme gets darker steps, a dark theme lighter ones.
// - The tones are meanings, not colours: `up` green, `down` red, `warn` amber, `flat` grey. A work's state is drawn in
//   them too (a dot, a plan's mark, the tint of a strip that waits: `--k-mark-*` in kit/kit.css), so a state reads in
//   every theme, one a person made included.
// The panel writes them as theme tokens (`--series-1…6`, `--tone-up/down/warn/flat`, shell/themes.ts), the kit reads
// them as `--k-series-*`, `--k-tone-*` and `--k-mark-*` (kit/kit.css). Pure, without DOM: themes.ts reads it, and so does
// scripts/panel-check.ts.

import { Blend, Contrast, Hct, argbFromHex, hexFromArgb } from '@material/material-color-utilities';

/** The colours of a card's data in one mode, `#rrggbb`: the series in their order and the three tones. */
export interface DataColors {
    series: string[];
    up: string;
    down: string;
    /** Amber: a thing waits for the person (a question, a step to allow). */
    warn: string;
    flat: string;
}

/** What they are made of: the mode's background, text and accent, and the surfaces a chart is drawn on. */
export interface DataColorsFrom {
    bg: string;
    text: string;
    accent: string;
    /** Sheets a card lies on besides `bg` (a desk widget, a card of the chat), `#rrggbb`. */
    surfaces?: string[];
}

/** How many series a card can name: `lines` of `series` (up to 4), parts of `donut` and `shares` (up to 6). */
export const SERIES = 6;

/** Hue families of the series after the first, HCT degrees: blue, orange, aqua, gold, magenta, green, violet, red. */
const FAMILIES = [261, 42, 174, 77, 357, 144, 294, 22];
/** A family closer to the accent than this (degrees) is the accent's own: series 1 stands for it. */
const NEAR = 30;
/** HCT hues of the meanings: green for good, red for bad. */
const UP_HUE = 144;
const DOWN_HUE = 24;
/** HCT hue of «waits for you»: amber, between the red of `down` and the green of `up`. */
const WARN_HUE = 56;
/** Contrast of a mark against its surface (WCAG 1.4.11); MCU keeps a little margin over it. */
const RATIO = 3;
/** Chroma asked of the series (raised where a hue needs more to read as a colour): softer on dark surfaces. */
const CHROMA = { light: 60, dark: 64 };
/** Below this the accent has no hue to follow (grey, black, white): series 1 is the first family. */
const GREY = 10;
/** Tones to try for each family on a light surface and on a dark one; each is then moved to keep its contrast. */
const TONES = { light: [38, 44, 50, 56], dark: [50, 56, 62] };
/** Where a mark's OKLCH lightness reads well: not lost in the text's darkness, not washed out. */
const BAND = { light: [0.43, 0.78], dark: [0.48, 0.7] };
/** Below this OKLCH chroma a colour reads as grey and stops telling series apart. */
const GREYISH = 0.105;
/** Distances (OKLab ×100) at which two neighbours are told apart: normal eyes, colour-blind eyes. */
const PART_NORMAL = 15;
const PART_CVD = 8;
/**
 * Lines of a `series` (up to `LINES`) cross each other: each of them parts from each. Past them, series that are not
 * neighbours (a ring of a donut closes) are asked less.
 */
const LINES = 4;
const FAR = 1.6;
/** Parting this well is enough: past it the usual order of families wins. */
const ENOUGH = 1.15;
/** How many unfinished palettes the search keeps at each step. */
const BEAM = 64;

const clamp = (value: number, min: number, max: number): number => Math.min(max, Math.max(min, value));

/** Distance of two hues on the circle, 0–180. */
const apart = (a: number, b: number): number => {
    const turn = Math.abs(a - b) % 360;
    return turn > 180 ? 360 - turn : turn;
};

const HEX = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i;
/** `#rgb` or `#rrggbb` as `#rrggbb`; anything else (`rgba(…)`, a name) is not read here. */
const full = (hex: string): string => (hex.length === 4 ? `#${[...hex.slice(1)].map((c) => c + c).join('')}` : hex).toLowerCase();

/** HCT tone (L*) of a colour. */
const toneOf = (hex: string): number => Hct.fromInt(argbFromHex(full(hex))).tone;

/**
 * The tone nearest to `wanted` that keeps `RATIO` against every surface: lighter than all of them when the marks are
 * lighter (`up`), darker otherwise. Where no tone can (a mid-grey page), the marks stay colours rather than turn white
 * or black.
 */
function keptTone(wanted: number, surfaces: number[], up: boolean): number {
    if (up) return clamp(Math.max(wanted, ...surfaces.map((tone) => Contrast.lighterUnsafe(tone, RATIO))), 0, 85);
    return clamp(Math.min(wanted, ...surfaces.map((tone) => Contrast.darkerUnsafe(tone, RATIO))), 20, 100);
}

type Vec = [number, number, number];

/** Linear sRGB of an ARGB colour. */
const linear = (argb: number): Vec =>
    [16, 8, 0].map((shift) => {
        const c = ((argb >> shift) & 255) / 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    }) as Vec;

/** OKLab of linear sRGB (Björn Ottosson, 2020). */
function oklab([r, g, b]: Vec): Vec {
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [
        0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ];
}

/** How protanopia and deuteranopia see linear sRGB (Machado, Oliveira, Fernandes 2009, full severity). */
const PROTAN: Vec[] = [
    [0.152286, 1.052583, -0.204868],
    [0.114503, 0.786281, 0.099216],
    [-0.003882, -0.048116, 1.051998],
];
const DEUTAN: Vec[] = [
    [0.367322, 0.860646, -0.227968],
    [0.280085, 0.672501, 0.047413],
    [-0.01182, 0.04294, 0.968881],
];
const seen = (rgb: Vec, matrix: Vec[]): Vec => matrix.map((row) => clamp(row[0] * rgb[0] + row[1] * rgb[1] + row[2] * rgb[2], 0, 1)) as Vec;

/** A colour as the search weighs it: as normal eyes and as the two common colour-blind eyes see it. */
interface Swatch {
    hex: string;
    /** Index in FAMILIES (the accent's own: -1), and how far its tone is from the middle one (0 is the middle). */
    family: number;
    off: number;
    normal: Vec;
    protan: Vec;
    deutan: Vec;
}

/** A colour in OKLab as normal eyes, protanopia and deuteranopia see it. */
function seenOf(argb: number): Pick<Swatch, 'normal' | 'protan' | 'deutan'> {
    const rgb = linear(argb);
    return { normal: oklab(rgb), protan: oklab(seen(rgb, PROTAN)), deutan: oklab(seen(rgb, DEUTAN)) };
}

function swatch(hue: number, chroma: number, tone: number, family: number, off: number): Swatch {
    const argb = Hct.from(hue, chroma, tone).toInt();
    return { hex: hexFromArgb(argb), family, off, ...seenOf(argb) };
}

/** OKLCH chroma of a swatch. */
const colourOf = (one: Swatch): number => Math.hypot(one.normal[1], one.normal[2]);

/** A swatch whose chroma is raised, as far as the screen allows, until it reads as a colour. */
function vivid(hue: number, chroma: number, tone: number, family: number, off: number): Swatch {
    let made = swatch(hue, chroma, tone, family, off);
    for (let more = chroma + 8; colourOf(made) < GREYISH && more <= 120; more += 8) made = swatch(hue, more, tone, family, off);
    return made;
}

const distance = (a: Vec, b: Vec): number => 100 * Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);

/** How well two colours part, 1 and more is enough: the weakest of normal eyes and colour-blind ones. */
const part = (a: Swatch, b: Swatch): number =>
    Math.min(distance(a.normal, b.normal) / PART_NORMAL, distance(a.protan, b.protan) / PART_CVD, distance(a.deutan, b.deutan) / PART_CVD);

/**
 * The hue of a family turned toward the accent by MCU's harmonize (up to 15°): the meanings take all of it, the series
 * half (`share`), so that a blue stays a blue next to a lime accent.
 */
function leaned(hue: number, source: number | null, share = 1): number {
    if (source === null) return hue;
    const turned = Hct.fromInt(Blend.harmonize(Hct.from(hue, 40, 50).toInt(), source)).hue;
    const turn = ((turned - hue + 540) % 360) - 180;
    return (hue + turn * share + 360) % 360;
}

/** An unfinished palette of the search: its colours, how well its worst pair parts, how unusual it is. */
interface Chain {
    picks: Swatch[];
    worst: number;
    odd: number;
}

/**
 * Orders the pool after `first` into a palette: each palette is as good as its worst pair (neighbours fully, the others
 * a little less). With `usual`, past «enough» the usual order of families and the middle tones win, so themes look
 * alike.
 */
function search(first: Swatch, pool: Swatch[], usual: boolean): Chain {
    let beams: Chain[] = [{ picks: [first], worst: Infinity, odd: 0 }];
    for (let step = 1; step < SERIES; step += 1) {
        const next: Chain[] = [];
        for (const chain of beams) {
            const used = new Set(chain.picks.map((one) => one.family));
            const last = chain.picks[chain.picks.length - 1];
            for (const one of pool) {
                if (used.has(one.family)) continue;
                const score = Math.min(part(last, one), ...chain.picks.slice(0, -1).map((other) => part(other, one) * (step < LINES ? 1 : FAR)));
                // Early places prefer early families: blue second, orange third, as the families are listed.
                const odd = chain.odd + (one.family + one.off * 2) * (SERIES + 1 - step);
                next.push({ picks: [...chain.picks, one], worst: Math.min(chain.worst, score), odd });
            }
        }
        if (!next.length) break;
        const cap = usual ? ENOUGH : Infinity;
        next.sort((a, b) => Math.min(b.worst, cap) - Math.min(a.worst, cap) || a.odd - b.odd || b.worst - a.worst);
        beams = next.slice(0, BEAM);
    }
    return beams[0];
}

const made = new Map<string, DataColors>();

/**
 * The colours of a card's data for one mode from its three colours. Colours that are not `#rgb`/`#rrggbb` fall back:
 * a white `bg`, a black `text`, a grey accent. The same colours give the same palette (and it is remembered).
 */
export function dataColors(from: DataColorsFrom): DataColors {
    const bg = HEX.test(from.bg) ? full(from.bg) : '#ffffff';
    const text = HEX.test(from.text) ? full(from.text) : '#000000';
    const accent = HEX.test(from.accent) ? full(from.accent) : '#808080';
    const sheets = (from.surfaces ?? []).filter((one) => HEX.test(one)).map(full);
    const key = [bg, text, accent, ...sheets].join(' ');
    const known = made.get(key);
    if (known) return known;

    // Toward the text: on light surfaces the marks are darker than them, on dark ones lighter. A sheet on the text's
    // other side (a white card in a dark theme) holds no text of the theme, so it does not count.
    const textTone = toneOf(text);
    const up = textTone > toneOf(bg);
    const surfaces = [bg, ...sheets].map(toneOf).filter((tone) => (up ? tone < textTone : tone > textTone));
    const place = up ? 'dark' : 'light';
    const tones = [...new Set(TONES[place].map((tone) => Math.round(keptTone(tone, surfaces, up) * 10) / 10))];
    const middle = (tones.length - 1) / 2;
    const [low, high] = BAND[place];
    const fits = (one: Swatch): boolean => colourOf(one) >= GREYISH && one.normal[0] >= low && one.normal[0] <= high;
    const seed = Hct.fromInt(argbFromHex(accent));
    const source = seed.chroma >= GREY ? argbFromHex(accent) : null;
    const chroma = CHROMA[place];

    // Series 1: the accent's hue and, within reason, its chroma, at the tone nearest its own that reads well.
    const firstHue = source === null ? FAMILIES[0] : seed.hue;
    const firstChroma = source === null ? chroma : clamp(seed.chroma, chroma - 12, chroma + 12);
    const firsts = tones
        .map((tone, index) => vivid(firstHue, firstChroma, tone, -1, Math.abs(index - middle)))
        .sort((a, b) => Math.abs(toneOf(a.hex) - seed.tone) - Math.abs(toneOf(b.hex) - seed.tone));
    const first = firsts.find(fits) ?? firsts[0];

    // The rest: families that are not the accent's own, at every tone, read well and leaned toward the accent.
    const all: Swatch[] = [];
    FAMILIES.forEach((family, index) => {
        const hue = leaned(family, source, 0.5);
        if (source !== null && apart(hue, seed.hue) < NEAR) return;
        tones.forEach((tone, step) => all.push(vivid(hue, chroma, tone, index, Math.abs(step - middle))));
    });
    const pool = all.some(fits) ? all.filter(fits) : all;

    // A short beam search over the order, run twice: once preferring the usual order of families and the middle tones
    // once a palette parts «enough», once for the best parting alone; the usual one wins unless it parts worse.
    const usual = search(first, pool, true);
    const best = usual.worst >= Math.min(1, ENOUGH) ? usual : search(first, pool, false);
    const chosen = [...(best.worst > usual.worst ? best : usual).picks];
    // Fewer families than series (an accent between two of them leaves seven): the families again, at the far tone.
    for (let index = 0; chosen.length < SERIES; index += 1) chosen.push(vivid(FAMILIES[index % FAMILIES.length], chroma, tones[tones.length - 1], -2, 0));

    const mid = tones[Math.floor(middle)];
    const meaning = (hue: number, extra: number): string => vivid(leaned(hue, source), chroma + extra, mid, -2, 0).hex;
    const colors: DataColors = {
        series: chosen.map((one) => one.hex),
        up: meaning(UP_HUE, 4),
        down: meaning(DOWN_HUE, 12),
        warn: meaning(WARN_HUE, 32),
        flat: hexFromArgb(Hct.from(Hct.fromInt(argbFromHex(text)).hue, 4, mid).toInt()),
    };
    made.set(key, colors);
    return colors;
}

/** The contrast ratio of two colours (WCAG 2), counted from their tones as MCU does. */
export const contrastOf = (a: string, b: string): number => Contrast.ratioOfTones(toneOf(a), toneOf(b));

/** How far apart two colours stand (OKLab distance ×100) for normal eyes, protanopia and deuteranopia. */
export function apartOf(a: string, b: string): { normal: number; protan: number; deutan: number } {
    const one = seenOf(argbFromHex(full(a)));
    const two = seenOf(argbFromHex(full(b)));
    return { normal: distance(one.normal, two.normal), protan: distance(one.protan, two.protan), deutan: distance(one.deutan, two.deutan) };
}

const RGBA = /^rgba?\(\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*(?:,\s*([\d.]+)\s*)?\)$/i;

/** A sheet's colour laid over `under` (`#rrggbb`): `#rgb`, `#rrggbb` or `rgb(a)(…)`; a gradient or a name is null. */
export function solidOver(value: string | undefined, under: string): string | null {
    const raw = value?.trim() ?? '';
    if (HEX.test(raw)) return full(raw);
    const parts = RGBA.exec(raw);
    if (!parts) return null;
    const opacity = parts[4] === undefined ? 1 : clamp(Number(parts[4]), 0, 1);
    const base = argbFromHex(full(under));
    const channel = (value: string, shift: number): string =>
        Math.round(clamp(Number(value), 0, 255) * opacity + ((base >> shift) & 255) * (1 - opacity))
            .toString(16)
            .padStart(2, '0');
    return `#${channel(parts[1], 16)}${channel(parts[2], 8)}${channel(parts[3], 0)}`;
}

/** The sheets a card of a theme lies on, by the theme's token names (shell/themes.ts): a desk widget, glass, a card. */
const SHEETS = ['widget-bg', 'strong-bg', 'glass-bg', 'card'];

/**
 * The data tokens of a theme's mode from its tokens (`bg`, `text`, `accent` and the sheets): what themes.ts writes next
 * to them. A mode without a readable `bg` gets none: the kit's own colours stand (kit/kit.css).
 */
export function dataTokensOf(tokens: Record<string, string>): Record<string, string> {
    const bg = solidOver(tokens.bg, '#ffffff');
    if (!bg) return {};
    const text = solidOver(tokens.text, bg);
    if (!text) return {};
    const accent = solidOver(tokens.accent, bg) ?? text;
    const surfaces = SHEETS.map((name) => solidOver(tokens[name], bg)).filter((one): one is string => one !== null);
    return dataTokens(dataColors({ bg, text, accent, surfaces }));
}

/** The colours as theme tokens: `series-1…6`, `tone-up`, `tone-down`, `tone-warn`, `tone-flat`. */
export function dataTokens(colors: DataColors): Record<string, string> {
    const tokens: Record<string, string> = {};
    colors.series.forEach((hex, index) => {
        tokens[`series-${index + 1}`] = hex;
    });
    tokens['tone-up'] = colors.up;
    tokens['tone-down'] = colors.down;
    tokens['tone-warn'] = colors.warn;
    tokens['tone-flat'] = colors.flat;
    return tokens;
}

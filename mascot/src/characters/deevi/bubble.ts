// Deevi's bubble (the designer's handoff 1.2.0, 24.11.2026): a clear shell in a pale, cooler shade of the mood's colour,
// and light inside it. Since the handoff of 28.11.2026 the light is a core in the body's own shape that fills the shell,
// in the mood's colour (his own lime at rest), with two soft balls in a lighter and a warmer shade drifting over it.
// The colours come from the mood's colour the same way for both bodies, so the flat one and the 3D one agree; the
// motion of the light is the rig's (rig.ts `innerOf`).
//
// Colour maths, as in the handoff: r128 shifted hue and mixed the shades on the raw sRGB numbers, and mixed the shell
// toward white in linear light. Kept, so the shades are the designer's.

/** sRGB, each 0..1. */
export type RGB = [number, number, number];

const WHITE: RGB = [1, 1, 1];

const toLinear = (c: number): number => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const toSrgb = (c: number): number => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);
const clamp01 = (v: number): number => Math.max(0, Math.min(1, v));

/** `a` toward `b` by `t`, on the sRGB numbers. */
const mixRaw = (a: RGB, b: RGB, t: number): RGB => [0, 1, 2].map((i) => a[i] + (b[i] - a[i]) * t) as RGB;

/** `a` toward `b` by `t`, in linear light; the result in sRGB. */
export const mixLinear = (a: RGB, b: RGB, t: number): RGB =>
    [0, 1, 2].map((i) => toSrgb(toLinear(a[i]) + (toLinear(b[i]) - toLinear(a[i])) * t)) as RGB;

/** Hue, saturation and lightness shifted on the sRGB numbers, as three's `offsetHSL` did on raw colours. */
function offsetHsl([r, g, b]: RGB, dh: number, ds: number, dl: number): RGB {
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    let h = 0;
    let s = 0;
    const l = (min + max) / 2;
    if (min !== max) {
        const d = max - min;
        s = l <= 0.5 ? d / (max + min) : d / (2 - max - min);
        if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
        else if (max === g) h = (b - r) / d + 2;
        else h = (r - g) / d + 4;
        h /= 6;
    }
    h = (((h + dh) % 1) + 1) % 1;
    s = clamp01(s + ds);
    const L = clamp01(l + dl);
    if (s === 0) return [L, L, L];
    const p = L <= 0.5 ? L * (1 + s) : L + s - L * s;
    const q = 2 * L - p;
    const hue = (t: number): number => {
        const u = ((t % 1) + 1) % 1;
        if (u < 1 / 6) return q + (p - q) * 6 * u;
        if (u < 1 / 2) return p;
        if (u < 2 / 3) return q + (p - q) * 6 * (2 / 3 - u);
        return q;
    };
    return [hue(h + 1 / 3), hue(h), hue(h - 1 / 3)];
}

export interface BubbleColors {
    /** The light inside: the core in the mood's colour, then a lighter shade and a warmer, brighter one. */
    inner: [RGB, RGB, RGB];
    /** The shell: a cooler, paler shade. */
    shell: RGB;
}

/** The bubble's colours for a mood's colour (`DeeviState.color`, sRGB 0–255). */
export function bubbleOf(color: readonly number[]): BubbleColors {
    const core: RGB = [color[0] / 255, color[1] / 255, color[2] / 255];
    return {
        inner: [core, mixRaw(core, WHITE, 0.55), offsetHsl(core, -0.07, 0.1, 0.1)],
        shell: mixLinear(offsetHsl(core, 0.12, -0.1, 0), WHITE, 0.55),
    };
}

/** The light inside, drawn in this order: the core, the body's own shape at 88 % that fills the shell and barely moves,
 * then two soft balls drifting over it. For each: its shape, size (the core's scale of the body, a ball's radius) and
 * brightness, how far and how fast it drifts and where in its path it starts, how much it swells with the talking
 * mouth, and `falloff`, how its light fades toward the edge (`pow(facing, falloff)`: under 1 stays bright almost to the
 * edge, over 1 fades early). Units as in rig.ts (the body is 2 × 2.2). */
export const INNER = [
    { shape: 'body', r: 0.88, alpha: 1.0, ax: 0.03, ay: 0.03, speed: 0.6, phase: 0, swell: 0.04, falloff: 0.55 },
    { shape: 'ball', r: 0.72, alpha: 0.85, ax: 0.24, ay: 0.22, speed: 0.9, phase: 2.1, swell: 0.14, falloff: 1.3 },
    { shape: 'ball', r: 0.64, alpha: 0.85, ax: 0.26, ay: 0.24, speed: 1.15, phase: 4.2, swell: 0.14, falloff: 1.3 },
] as const;

/** The 3D light's brightness at `rho` of the way from its middle (0) to its edge (1), seen flat: the surface there faces
 * the viewer by √(1 − rho²), raised to `falloff`. */
export const glowAt = (rho: number, falloff: number): number => (1 - Math.min(1, rho * rho)) ** (falloff / 2);

export const cssRgb = (c: RGB, alpha = 1): string =>
    `rgba(${Math.round(c[0] * 255)},${Math.round(c[1] * 255)},${Math.round(c[2] * 255)},${alpha})`;

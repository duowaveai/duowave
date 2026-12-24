// The colour of an app's page, out of its own picture (docs/plans/app-windows.md): the hue the picture has most of,
// weighed by how full it is. Pure: tested by hue.test.ts.

/** Hue in twelfths of a turn: near shades of one colour count together. */
const BINS = 24;

/** The strongest colour of RGBA pixels as `rgb(…)`; a grey picture has none. */
export function strongestHue(pixels: ArrayLike<number>): string | null {
    const weight = new Float64Array(BINS);
    const sums = Array.from({ length: BINS }, () => [0, 0, 0]);
    let seen = 0;
    for (let at = 0; at + 3 < pixels.length; at += 4) {
        const alpha = pixels[at + 3] / 255;
        if (alpha < 0.4) continue;
        seen += alpha;
        const [r, g, b] = [pixels[at], pixels[at + 1], pixels[at + 2]];
        const high = Math.max(r, g, b);
        const low = Math.min(r, g, b);
        const spread = high - low;
        if (spread < 24 || high < 40) continue;
        const turn = high === r ? ((g - b) / spread + 6) % 6 : high === g ? (b - r) / spread + 2 : (r - g) / spread + 4;
        const bin = Math.floor((turn / 6) * BINS) % BINS;
        const strength = alpha * (spread / high) * (spread / 255);
        weight[bin] += strength;
        sums[bin][0] += r * strength;
        sums[bin][1] += g * strength;
        sums[bin][2] += b * strength;
    }
    let best = 0;
    for (let bin = 1; bin < BINS; bin++) if (weight[bin] > weight[best]) best = bin;
    // A picture that is all but grey stays without a colour: a speck of red is not its colour.
    if (seen === 0 || weight[best] / seen < 0.02) return null;
    return `rgb(${sums[best].map((sum) => Math.round(sum / weight[best])).join(', ')})`;
}

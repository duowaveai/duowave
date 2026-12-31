/** The signs of the speakers' clocks: seven segments and a matrix of dots. In millimetres around a sign's middle, y down. */

/** Which segments a digit lights. */
const SEGMENTS: Record<string, string> = {
    '0': 'abcdef',
    '1': 'bc',
    '2': 'abged',
    '3': 'abgcd',
    '4': 'fgbc',
    '5': 'afgcd',
    '6': 'afgedc',
    '7': 'abc',
    '8': 'abcdefg',
    '9': 'abcdfg',
};

/** Rows of a digit three dots wide and five high. */
const DOTS: Record<string, string> = {
    '0': '111 101 101 101 111',
    '1': '010 110 010 010 111',
    '2': '111 001 111 100 111',
    '3': '111 001 111 001 111',
    '4': '101 101 111 001 001',
    '5': '111 100 111 001 111',
    '6': '111 100 111 101 111',
    '7': '111 001 001 001 001',
    '8': '111 101 111 101 111',
    '9': '111 101 111 001 111',
};

const r = (n: number): number => Math.round(n * 100) / 100;

/** A digit of seven segments as lines for a round pen `t` thick: `w` wide and `h` high with the pen. */
export function segments(char: string, w: number, h: number, t: number): string {
    const x = (w - t) / 2;
    const y = (h - t) / 2;
    const e = t * 0.74;
    const flat = (at: number): string => `M${r(e - x)} ${r(at)}H${r(x - e)}`;
    const up = (at: number, from: number): string => `M${r(at)} ${r(from + e)}V${r(from + y - e)}`;
    const lines: Record<string, string> = { a: flat(-y), g: flat(0), d: flat(y), f: up(-x, -y), b: up(x, -y), e: up(-x, 0), c: up(x, 0) };
    return [...(SEGMENTS[char] ?? '')].map((name) => lines[name]).join('');
}

/** A digit of square dots that stand `pitch` apart. */
export function dots(char: string, pitch: number): string {
    const side = pitch * 0.8;
    return (DOTS[char] ?? '')
        .split(' ')
        .flatMap((line, row) => [...line].map((on, column) => (on === '1' ? `M${r((column - 1) * pitch - side / 2)} ${r((row - 2) * pitch - side / 2)}h${r(side)}v${r(side)}h${r(-side)}z` : '')))
        .join('');
}

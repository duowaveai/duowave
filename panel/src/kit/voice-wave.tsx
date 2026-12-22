// The two waves of the voice, as the phone draws them (its ChatVoice.kt and Divi.kt; owner 22.12: «сделай как в
// телефоне»): the dictation's wave running from the end as the voice comes, and the call's dots beside DiVi. Both read
// the level each frame by a function, so nothing is drawn again by Preact for a sound. Their colour is the text's.

import { useEffect, useRef } from 'preact/hooks';

import './areas/line-voice.css';

type Draw = (paint: CanvasRenderingContext2D, width: number, height: number, seconds: number, now: number) => void;

/** A canvas as sharp as the screen, drawn each frame while it stands; hidden windows get no frames. */
function useFrames(make: () => Draw): preact.RefObject<HTMLCanvasElement> {
    const host = useRef<HTMLCanvasElement>(null);
    const maker = useRef(make);
    useEffect(() => {
        const canvas = host.current;
        const paint = canvas?.getContext('2d');
        if (!canvas || !paint) return;
        const draw = maker.current();
        let last = 0;
        let inked = 0;
        let frame = requestAnimationFrame(function next(now) {
            frame = requestAnimationFrame(next);
            const width = canvas.clientWidth;
            const height = canvas.clientHeight;
            const sharp = window.devicePixelRatio || 1;
            if (canvas.width !== Math.round(width * sharp) || canvas.height !== Math.round(height * sharp)) {
                canvas.width = Math.round(width * sharp);
                canvas.height = Math.round(height * sharp);
                inked = 0;
            }
            // The theme may change under it: the colour is read again now and then, not each frame.
            if (!inked || now - inked > 500) {
                inked = now;
                paint.fillStyle = getComputedStyle(canvas).color;
            }
            paint.setTransform(sharp, 0, 0, sharp, 0, 0);
            paint.clearRect(0, 0, width, height);
            draw(paint, width, height, last ? Math.min(0.1, (now - last) / 1000) : 0, now / 1000);
            last = now;
        });
        return () => cancelAnimationFrame(frame);
    }, []);
    return host;
}

/** An upright bar with round ends, its middle on the canvas's middle. */
function bar(paint: CanvasRenderingContext2D, x: number, middle: number, width: number, height: number): void {
    paint.beginPath();
    paint.roundRect(x - width / 2, middle - height / 2, width, height, width / 2);
    paint.fill();
}

/** Bars kept: the widest card shows no more. */
const WAVE = 200;
/** A bar each 50 ms. */
const STEP = 0.05;
/** How fast a bar follows the voice, per second: up quickly with a word, down more slowly after it. */
const RISE = 30;
const FALL = 10;

/** The dictation's wave: the newest bar at the end, the whole row gliding toward the start; a dot in silence. */
export function DictationWave({ level }: { level: () => number }) {
    const heard = useRef(level);
    heard.current = level;
    const host = useFrames(() => {
        const history = new Float32Array(WAVE);
        let eased = 0;
        let since = 0;
        return (paint, width, height, seconds) => {
            const now = heard.current();
            eased += (now - eased) * Math.min(1, seconds * (now > eased ? RISE : FALL));
            since += seconds;
            while (since >= STEP) {
                since -= STEP;
                history.copyWithin(1, 0);
                history[0] = eased;
            }
            const pitch = 5;
            const thick = 3;
            const end = width - thick / 2 + pitch * (1 - since / STEP);
            for (let i = 0; i < WAVE; i++) {
                const x = end - i * pitch;
                if (x < -thick) break;
                paint.globalAlpha = 0.35 + 0.65 * Math.min(1, history[i] * 3);
                bar(paint, x, height / 2, thick, Math.max(thick, history[i] * height));
            }
        };
    });
    return <canvas ref={host} class="k-dict-wave" aria-hidden="true" />;
}

const DOTS = 9;
const DOT_PITCH = 9;
const DOT = 4;

export type TalkLook = 'listen' | 'think' | 'speak' | 'idle';

/** One side of the call's dots: the newest next to DiVi, the older farther and lower. */
export function TalkDots({ side, look, level }: { side: 'left' | 'right'; look: TalkLook; level: () => number }) {
    const heard = useRef(level);
    heard.current = level;
    const looks = useRef(look);
    looks.current = look;
    const host = useFrames(() => {
        const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
        const history = new Float32Array(DOTS);
        const shown = new Float32Array(DOTS);
        let since = 0;
        let bright = 0.35;
        return (paint, width, height, seconds, now) => {
            const playing = looks.current;
            since += seconds;
            while (since >= 0.06) {
                since -= 0.06;
                history.copyWithin(1, 0);
                history[0] = playing === 'listen' ? heard.current() : 0;
            }
            bright += ((playing === 'idle' ? 0.35 : 0.85) - bright) * Math.min(1, seconds * 8);
            paint.globalAlpha = bright;
            for (let i = 0; i < DOTS; i++) {
                const wanted =
                    playing === 'listen'
                        ? history[i] * (1 - (0.5 * i) / DOTS)
                        : still || playing === 'idle'
                          ? 0
                          : playing === 'think'
                            ? 0.22 * Math.max(0, Math.sin(now * 5 - i * 0.8))
                            : (0.25 + 0.45 * Math.abs(Math.sin(now * 7.3 - i * 0.5) * Math.sin(now * 2.9 + 1 - i * 0.3))) * (1 - (0.5 * i) / DOTS);
                shown[i] += (wanted - shown[i]) * Math.min(1, seconds * 18);
                const from = DOT / 2 + i * DOT_PITCH;
                bar(paint, side === 'left' ? width - from : from, height / 2, DOT, DOT + shown[i] * (height - DOT));
            }
        };
    });
    return <canvas ref={host} class="k-talk-dots" style={{ width: `${(DOTS - 1) * DOT_PITCH + DOT}px` }} aria-hidden="true" />;
}

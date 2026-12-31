// The speaker's body: one picture for a model, painted here in the colour of this very speaker.
//
// A file of pictures/ holds the model photographed without its paint, one part under another: the light that falls on
// the paint (one part for each paint, grey), everything that has none (a dark lid, glass, highlights, a violet tab) and
// the mask of the body. The light times the colour, the rest over it, the mask around: a model weighs as much as one
// small photograph in every colour it is sold in, and a new colour is a line in pictures.ts. The light of the assistant,
// the time and the shadow are drawn by models.tsx over it and under it.
//
// The painting reads nothing back from the canvas, so it needs no permission of the page's content policy.

import { useLayoutEffect, useRef } from 'preact/hooks';

import type { Picture } from './types';

const files = new Map<string, Promise<HTMLImageElement>>();

function load(src: string): Promise<HTMLImageElement> {
    const known = files.get(src);
    if (known) return known;
    const file = new Promise<HTMLImageElement>((resolve, reject) => {
        const image = new Image();
        image.onload = () => resolve(image);
        image.onerror = () => reject(new Error(`no picture ${src}`));
        image.src = src;
    });
    // A picture that did not come (the hub was restarting) is asked for again the next time it is needed.
    file.catch(() => files.delete(src));
    files.set(src, file);
    return file;
}

function sheet(width: number, height: number): { canvas: HTMLCanvasElement; at: CanvasRenderingContext2D } {
    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const at = canvas.getContext('2d');
    if (!at) throw new Error('no canvas');
    return { canvas, at };
}

/** The body in its paints. The parts are as wide as the file and lie from its top: the paints' light, the rest, the mask. */
function paint(file: HTMLImageElement, paints: string[]): HTMLCanvasElement {
    const width = file.naturalWidth;
    const height = file.naturalHeight / (paints.length + 2);
    const body = sheet(width, height);
    const part = (to: CanvasRenderingContext2D, index: number): void => to.drawImage(file, 0, index * height, width, height, 0, 0, width, height);
    paints.forEach((color, index) => {
        const layer = sheet(width, height);
        part(layer.at, index);
        layer.at.globalCompositeOperation = 'multiply';
        layer.at.fillStyle = `#${color}`;
        layer.at.fillRect(0, 0, width, height);
        body.at.globalCompositeOperation = index ? 'lighter' : 'source-over';
        body.at.drawImage(layer.canvas, 0, 0);
    });
    body.at.globalCompositeOperation = 'lighter';
    part(body.at, paints.length);
    body.at.globalCompositeOperation = 'destination-in';
    part(body.at, paints.length + 1);
    return body.canvas;
}

/** The last painted bodies: a minute, a stage or a second place with the same speaker paint nothing anew. */
const painted = new Map<string, HTMLCanvasElement>();
const KEPT = 12;

const keyOf = (picture: Picture, color: string): string => `${picture.src} ${picture.colors[color]}`;

/** Whether the body is at hand, so its frame need not wait. */
export const isPainted = (picture: Picture, color: string): boolean => painted.has(keyOf(picture, color));

function keep(key: string, body: HTMLCanvasElement): HTMLCanvasElement {
    painted.delete(key);
    painted.set(key, body);
    for (const old of painted.keys()) {
        if (painted.size <= KEPT) break;
        painted.delete(old);
    }
    return body;
}

/** Puts the body in its place at the place's own size, by halves first: a weave made smaller at once would ripple. */
function put(place: HTMLCanvasElement, body: HTMLCanvasElement): void {
    const width = Math.min(body.width, Math.round(place.clientWidth * (window.devicePixelRatio || 1)));
    if (!width) return;
    let from = body;
    while (from.width >= width * 2) {
        const half = sheet(Math.round(from.width / 2), Math.round(from.height / 2));
        half.at.imageSmoothingQuality = 'high';
        half.at.drawImage(from, 0, 0, half.canvas.width, half.canvas.height);
        from = half.canvas;
    }
    place.width = width;
    place.height = Math.round((width * body.height) / body.width);
    const at = place.getContext('2d');
    if (!at) return;
    at.imageSmoothingQuality = 'high';
    at.drawImage(from, 0, 0, place.width, place.height);
}

/** The body of a speaker in one of its colours. While a new colour is painted, the former one stays. */
export function Body({ picture, color, onReady, onMissing }: { picture: Picture; color: string; onReady: () => void; onMissing: () => void }) {
    const place = useRef<HTMLCanvasElement>(null);
    const key = keyOf(picture, color);
    useLayoutEffect(() => {
        const canvas = place.current;
        if (!canvas) return;
        let body: HTMLCanvasElement | null = null;
        let gone = false;
        const show = (made: HTMLCanvasElement): void => {
            if (gone) return;
            body = keep(key, made);
            put(canvas, body);
            onReady();
        };
        const known = painted.get(key);
        if (known) show(known);
        else
            load(picture.src).then(
                (file) => show(painted.get(key) ?? paint(file, picture.colors[color].split('/'))),
                () => {
                    if (!gone) onMissing();
                },
            );
        // The place gets its size, or another one: the desk's hub, a turned phone, another scale of the page.
        const watch = new ResizeObserver(() => {
            if (body) put(canvas, body);
        });
        watch.observe(canvas);
        return () => {
            gone = true;
            watch.disconnect();
        };
    }, [key]);
    return <canvas ref={place} aria-hidden="true" />;
}

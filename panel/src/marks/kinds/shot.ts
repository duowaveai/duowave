// The small picture of a place, made of what is on the screen: the hub has a film's frame only where ffmpeg is
// installed, and the screen always has it (docs/plans/file-marks.md, section 3).

import type { SpotPlace } from '../model';

/** The longer side the hub keeps. */
const SIDE = 640;
/** Around a point this much of the picture is shown, and around a part a little more than the part. */
const AROUND = 0.36;
const MARGIN = 0.12;

type Drawn = HTMLImageElement | HTMLVideoElement | HTMLCanvasElement;

const sizeOf = (of: Drawn): [number, number] =>
    of instanceof HTMLImageElement ? [of.naturalWidth, of.naturalHeight] : of instanceof HTMLVideoElement ? [of.videoWidth, of.videoHeight] : [of.width, of.height];

/** The piece of a picture a spot is looked at in, in shares of it. */
export function pieceOf(spot: SpotPlace): { x: number; y: number; w: number; h: number } {
    const [w, h] = spot.w !== undefined && spot.h !== undefined ? [Math.min(1, spot.w * (1 + 2 * MARGIN)), Math.min(1, spot.h * (1 + 2 * MARGIN))] : [AROUND, AROUND];
    const middle = { x: spot.x + (spot.w ?? 0) / 2, y: spot.y + (spot.h ?? 0) / 2 };
    const inside = (at: number, side: number) => Math.min(Math.max(at - side / 2, 0), 1 - side);
    return { x: inside(middle.x, w), y: inside(middle.y, h), w, h };
}

/** How long a frame is waited for. */
const FRAME_MS = 6_000;

/** Whether the film told of it in time. */
const told = (film: HTMLVideoElement, event: 'loadeddata' | 'seeked') =>
    new Promise<boolean>((resolve) => {
        const timer = window.setTimeout(() => resolve(false), FRAME_MS);
        film.addEventListener(event, () => (window.clearTimeout(timer), resolve(true)), { once: true });
    });

/** A JPEG of it: whole, or the piece around `spot`. None when it is not drawn yet, or belongs to another site. */
export async function shotFrom(of: Drawn, spot?: SpotPlace | null): Promise<Blob | null> {
    // A film that was just moved has no frame of its new second for a moment.
    if (of instanceof HTMLVideoElement && of.seeking && !(await told(of, 'seeked'))) return null;
    if (of instanceof HTMLVideoElement && of.readyState < HTMLMediaElement.HAVE_CURRENT_DATA) return null;
    const [wide, high] = sizeOf(of);
    if (!wide || !high) return null;
    const piece = spot ? pieceOf(spot) : { x: 0, y: 0, w: 1, h: 1 };
    const [w, h] = [piece.w * wide, piece.h * high];
    const scale = Math.min(1, SIDE / Math.max(w, h));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(w * scale));
    canvas.height = Math.max(1, Math.round(h * scale));
    const paper = canvas.getContext('2d');
    if (!paper) return null;
    // A picture with nothing behind it stands on white, as the hub's small ones do.
    paper.fillStyle = '#fff';
    paper.fillRect(0, 0, canvas.width, canvas.height);
    try {
        paper.drawImage(of, piece.x * wide, piece.y * high, w, h, 0, 0, canvas.width, canvas.height);
        return await new Promise((resolve) => canvas.toBlob(resolve, 'image/jpeg', 0.85));
    } catch {
        return null;
    }
}

/** The frames of a film at these seconds, one after another, by a player nobody sees: after a restart the list has none. */
export async function framesOf(src: string, seconds: number[], each: (at: number, shot: Blob) => void, over: AbortSignal): Promise<void> {
    const film = document.createElement('video');
    film.muted = true;
    film.playsInline = true;
    film.preload = 'auto';
    film.src = src;
    try {
        if (!(await told(film, 'loadeddata'))) return;
        for (const at of seconds) {
            if (over.aborted) return;
            const there = told(film, 'seeked');
            film.currentTime = at;
            if (!(await there)) continue;
            const shot = await shotFrom(film);
            if (shot && !over.aborted) each(at, shot);
        }
    } finally {
        film.removeAttribute('src');
        film.load();
    }
}

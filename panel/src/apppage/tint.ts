// The light behind the head of an app's page (docs/plans/app-windows.md), taken from the app's own picture: read once
// on a tiny canvas and kept for this window of the panel. A picture that cannot be read leaves the page without it.

import { useEffect, useState } from 'preact/hooks';

import { APP_EMOJI } from '../app-icons';
import { strongestHue } from './hue';

const SIDE = 28;
const known = new Map<string, string | null>();

/** A built-in app's drawn icon as a picture of its own. */
function drawn(id: string): string | null {
    const icon = Object.prototype.hasOwnProperty.call(APP_EMOJI, id) ? APP_EMOJI[id] : null;
    if (!icon) return null;
    return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="${icon.viewBox}" width="${SIDE}" height="${SIDE}">${icon.body}</svg>`)}`;
}

async function read(src: string): Promise<string | null> {
    const image = new Image();
    image.src = src;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = SIDE;
    canvas.height = SIDE;
    const brush = canvas.getContext('2d', { willReadFrequently: true });
    if (!brush) return null;
    brush.drawImage(image, 0, 0, SIDE, SIDE);
    return strongestHue(brush.getImageData(0, 0, SIDE, SIDE).data);
}

/** `src`: the app's picture as the panel shows it; without one, the icon of a built-in app. */
export function useTint(id: string, src?: string | null): string | null {
    const [tint, setTint] = useState<string | null>(known.get(id) ?? null);
    useEffect(() => {
        const from = src ?? drawn(id);
        if (known.has(id) || !from) {
            setTint(known.get(id) ?? null);
            return;
        }
        let alive = true;
        void read(from)
            .catch(() => null)
            .then((found) => {
                known.set(id, found);
                if (alive) setTint(found);
            });
        return () => {
            alive = false;
        };
    }, [id, src]);
    return tint;
}

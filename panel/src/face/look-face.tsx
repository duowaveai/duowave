// A character drawn from its set of pictures (face/look.ts): the mood is a looped picture, a new mood fades in over the
// one before it, so the figure never blinks out. The one place that knows how: the pill, the call, the orbit and the
// marks only say the mood and give it a box.

import { useEffect, useRef, useState } from 'preact/hooks';

import type { MoodId } from '@duowave/mascot';

import { load, useMediaUrl } from '../ui/media';
import { BIG, type CharacterLook, fileFor, moodOf, placeFor } from './look';
import '../kit/areas/face.css';

const FADE_MS = 180;

function still(): boolean {
    try {
        return matchMedia('(prefers-reduced-motion: reduce)').matches;
    } catch {
        return false;
    }
}

export function LookFace({ look, mood, size }: { look: CharacterLook; mood: MoodId; /** The box's side in points. */ size: number }) {
    const set = moodOf(look, mood);
    const moving = useMediaUrl(fileFor(set, size, still())?.url);
    const waiting = useMediaUrl(set.still?.url);
    // Until the mood's animation is here its first frame stands: it is small and comes at once.
    const src = moving ?? waiting;
    const [layers, setLayers] = useState<{ src: string; key: number }[]>(() => (src ? [{ src, key: 0 }] : []));
    const next = useRef(1);

    // Every mood of the set beforehand: a mood that has to load would come late to a talk.
    useEffect(() => {
        const files = Object.values(look.moods).flatMap((one) => [one.still, fileFor(one, size, still())]);
        for (const url of new Set(files.map((file) => file?.url))) if (url) void load(url);
    }, [look, size > BIG]);

    useEffect(() => {
        if (!src) return;
        setLayers((was) => (was[was.length - 1]?.src === src ? was : [...was, { src, key: next.current++ }]));
        const gone = window.setTimeout(() => setLayers((was) => (was.length > 1 ? was.slice(-1) : was)), FADE_MS + 60);
        return () => window.clearTimeout(gone);
    }, [src]);

    const spot = placeFor(look, size);
    const place = { width: `${spot.side * 100}%`, height: `${spot.side * 100}%`, left: `${spot.left * 100}%`, top: `${spot.top * 100}%` };
    return (
        <span class="k-look" aria-hidden="true">
            {layers.map((one, at) => (
                <img key={one.key} class={at > 0 ? 'is-coming' : at < layers.length - 1 ? 'is-going' : undefined} src={one.src} alt="" style={place} draggable={false} />
            ))}
        </span>
    );
}

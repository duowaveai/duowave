// A film or a sound with its marks. The player is drawn by whoever has it and stands here from the first moment, marked
// or not: a film does not begin anew when marking starts. With marks it has our own row of controls (track.tsx).

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { isTime, type MarkPlace, type SpotPlace, type TimePlace } from '../model';
import { isMarked, isNow, type Layer } from './layer';
import { framesOf, shotFrom } from './shot';
import { Spots } from './spots';
import { Track, usePlaying } from './track';

/** A point stands on the frame this long around its second. */
const BEFORE = 0.4;
const AFTER = 0.8;
const round = (second: number): number => Math.round(second * 100) / 100;

/** `media`: the element that plays, once it is there. `film`: it has a picture. */
export function MarkedMedia({ layer, media, film, children }: { layer?: Layer; media: HTMLMediaElement | null; film: boolean; children: ComponentChildren }) {
    const marked = isMarked(layer);
    const video = film && media instanceof HTMLVideoElement ? media : null;
    const [shape, setShape] = useState(16 / 9);
    useEffect(() => {
        if (!video) return;
        const read = () => video.videoHeight > 0 && setShape(video.videoWidth / video.videoHeight);
        video.addEventListener('loadedmetadata', read);
        read();
        return () => video.removeEventListener('loadedmetadata', read);
    }, [video]);
    return (
        <div class={`k-mk-media${film ? ' is-film' : ' is-sound'}${marked ? ' is-marked' : ''}`} style={{ '--shape': `${shape}` }}>
            <div class="k-mk-canvas">
                {children}
                {marked && video && <Frame layer={layer} video={video} />}
            </div>
            {marked && <Row layer={layer} media={media} video={video} />}
        </div>
    );
}

/** The frame: a press stops the film and shows the point, and with nothing to mark plays it on. */
function Frame({ layer, video }: { layer: Layer; video: HTMLVideoElement }) {
    const { at } = usePlaying(video);
    const here = (place: TimePlace, key: string) => isNow(layer, key) || (at >= place.at - BEFORE && at <= (place.to ?? place.at) + AFTER);
    const seen: Layer = { ...layer, shown: layer.shown.filter((mark) => isTime(mark.place) && here(mark.place, mark.key)) };
    const pick = (spot: SpotPlace) => {
        video.pause();
        layer.pick({ at: round(video.currentTime), ...spot }, shotFrom(video));
    };
    const play = () => void (video.paused ? video.play().catch(() => undefined) : video.pause());
    return (
        <div class="k-mk-frame" onClick={(event) => !layer.on && !(event.target as Element).closest('button') && play()}>
            <Spots layer={seen} pick={pick} />
        </div>
    );
}

const hasFrame = (place: MarkPlace): boolean => isTime(place);

function Row({ layer, media, video }: { layer: Layer; media: HTMLMediaElement | null; video: HTMLVideoElement | null }) {
    const { at } = usePlaying(media);
    const { seconds } = layer;
    useEffect(() => {
        seconds.at = at;
        seconds.hear.forEach((hear) => hear());
    }, [at]);
    useEffect(() => {
        if (!media) return;
        seconds.stop = () => {
            media.pause();
            return { place: { at: round(media.currentTime) }, shot: video ? shotFrom(video) : undefined };
        };
        return () => {
            seconds.stop = undefined;
            seconds.at = 0;
        };
    }, [media, video]);
    // Those kept from before the window closed get their frames anew.
    const bare = video ? layer.bare(hasFrame) : [];
    const src = video?.currentSrc || video?.src;
    useEffect(() => {
        if (bare.length === 0 || !src) return;
        const over = new AbortController();
        const byTime = new Map<number, string[]>();
        for (const draft of bare) if (isTime(draft.place)) byTime.set(draft.place.at, [...(byTime.get(draft.place.at) ?? []), draft.key]);
        void framesOf(src, [...byTime.keys()], (second, shot) => byTime.get(second)?.forEach((key) => layer.give(key, shot)), over.signal);
        return () => over.abort();
    }, [src, bare.length > 0]);
    return <Track layer={layer} media={media} onStretch={(place) => layer.pick(place, video ? frameAt(video, place.at) : undefined)} />;
}

/** The frame of a second the film was just sent to: it is there once the player says so. */
async function frameAt(video: HTMLVideoElement, second: number): Promise<Blob | null> {
    if (video.seeking || Math.abs(video.currentTime - second) > 0.05)
        await new Promise<void>((resolve) => {
            const timer = window.setTimeout(resolve, 2_000);
            video.addEventListener('seeked', () => (window.clearTimeout(timer), resolve()), { once: true });
        });
    return shotFrom(video);
}


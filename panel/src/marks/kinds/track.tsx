// A film's or a sound's own row of controls while it has marks: a press on the track goes to a second, a pull along it
// marks a stretch, the numbers stand where their marks are. More than a few are small strokes, and a number only for
// the one that is on now.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { KPause, KPlay } from '../../kit/icons';
import { clock, isTime, type Shown, type TimePlace } from '../model';
import { GHOST, allOf, isNow, type Layer } from './layer';

/** More marks than this stand as strokes. */
const TIGHT = 9;
/** A pull shorter than this is a press, px. */
const MOVED = 8;
/** Two numbers nearer than this part of the track stand side by side. */
const NEAR = 1 / 40;

export interface Playing {
    at: number;
    long: number;
    on: boolean;
}

/** What a player is at, drawn as it goes. */
export function usePlaying(media: HTMLMediaElement | null): Playing {
    const [state, setState] = useState<Playing>({ at: 0, long: 0, on: false });
    useEffect(() => {
        if (!media) return;
        const read = () => setState({ at: media.currentTime, long: Number.isFinite(media.duration) ? media.duration : 0, on: !media.paused && !media.ended });
        const events = ['timeupdate', 'seeking', 'seeked', 'loadedmetadata', 'durationchange', 'play', 'pause', 'ended'];
        events.forEach((name) => media.addEventListener(name, read));
        read();
        return () => events.forEach((name) => media.removeEventListener(name, read));
    }, [media]);
    return state;
}

/** Goes to a second and stands there. */
export function goTo(media: HTMLMediaElement, at: number): void {
    media.pause();
    media.currentTime = Math.min(at, Number.isFinite(media.duration) ? media.duration : at);
}

type Timed = Shown & { place: TimePlace };

export function Track({ layer, media, after, onStretch }: { layer: Layer; media: HTMLMediaElement | null; after?: ComponentChildren; onStretch: (place: TimePlace) => void }) {
    const t = tr.marks;
    const { at, long, on } = usePlaying(media);
    const track = useRef<HTMLDivElement>(null);
    const from = useRef<number | null>(null);
    const [pull, setPull] = useState<TimePlace | null>(null);
    const timed = allOf(layer).filter((mark): mark is Timed => isTime(mark.place));
    const now = timed.find((mark) => isNow(layer, mark.key) && mark.key !== GHOST);
    useEffect(() => {
        if (media && now) goTo(media, now.place.at);
    }, [now?.key, layer.looked, media]);
    const share = (second: number) => (long > 0 ? Math.min(Math.max(second / long, 0), 1) : 0);
    const secondAt = (event: PointerEvent) => {
        const seen = track.current!.getBoundingClientRect();
        return Math.min(Math.max((event.clientX - seen.left) / seen.width, 0), 1) * long;
    };
    const stretch = (event: PointerEvent): TimePlace | null => {
        if (from.current === null || !layer.on) return null;
        const end = secondAt(event);
        const seen = track.current!.getBoundingClientRect();
        if (!long || (Math.abs(end - from.current) / long) * seen.width < MOVED) return null;
        const tenth = (second: number) => Math.round(second * 10) / 10;
        return { at: tenth(Math.min(from.current, end)), to: tenth(Math.max(from.current, end)) };
    };
    const play = () => {
        if (!media) return;
        if (media.paused || media.ended) void media.play().catch(() => undefined);
        else media.pause();
    };
    const step = (seconds: number) => media && goTo(media, Math.max(0, media.currentTime + seconds));
    return (
        <div class="k-mk-player">
            <button type="button" class="k-mk-play" onClick={play} aria-label={on ? t.pause : t.play}>
                {on ? <KPause size={18} /> : <KPlay size={18} />}
            </button>
            <time>{clock(at)}</time>
            <div
                ref={track}
                class={`k-mk-track${timed.length > TIGHT ? ' is-tight' : ''}`}
                role="slider"
                tabIndex={0}
                aria-label={t.track}
                aria-valuemin={0}
                aria-valuemax={Math.round(long)}
                aria-valuenow={Math.round(at)}
                aria-valuetext={clock(at)}
                onKeyDown={(event) => {
                    if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return;
                    event.preventDefault();
                    step(event.key === 'ArrowLeft' ? -1 : 1);
                }}
                onPointerDown={(event) => {
                    if (event.button || !media || (event.target as Element).closest('button')) return;
                    from.current = secondAt(event);
                    track.current?.setPointerCapture(event.pointerId);
                    goTo(media, from.current);
                }}
                onPointerMove={(event) => {
                    if (from.current === null || !media) return;
                    const place = stretch(event);
                    setPull(place);
                    media.currentTime = secondAt(event);
                }}
                onPointerUp={(event) => {
                    if (from.current === null) return;
                    const place = stretch(event);
                    from.current = null;
                    setPull(null);
                    if (!place || !media) return;
                    goTo(media, place.at);
                    onStretch(place);
                }}
                onPointerCancel={() => {
                    from.current = null;
                    setPull(null);
                }}
            >
                <i class="k-mk-bar" />
                <i class="k-mk-fill" style={{ width: `${share(at) * 100}%` }} />
                {[...timed.map((mark) => ({ key: mark.key, place: mark.place, now: isNow(layer, mark.key) })), ...(pull ? [{ key: 'pull', place: pull, now: true }] : [])].map(
                    ({ key, place, now }) => place.to !== undefined && <i key={`s${key}`} class={`k-mk-seg${now ? ' is-now' : ''}`} style={{ left: `${share(place.at) * 100}%`, width: `${(share(place.to) - share(place.at)) * 100}%` }} />,
                )}
                <i class="k-mk-head" style={{ left: `${share(at) * 100}%` }} />
                {timed.map((mark, index) => {
                    if (!mark.n) return null;
                    const beside = timed.length > TIGHT ? 0 : timed.slice(0, index).filter((other) => !!other.n && Math.abs(share(other.place.at) - share(mark.place.at)) < NEAR).length;
                    const here = at >= mark.place.at - 0.3 && at <= (mark.place.to ?? mark.place.at + 1);
                    return (
                        <button
                            key={mark.key}
                            type="button"
                            class={`k-mk-tick${isNow(layer, mark.key) ? ' is-now' : ''}${here ? ' is-here' : ''}`}
                            style={{ left: `${share(mark.place.at) * 100}%`, '--beside': beside }}
                            aria-label={`${t.mark(mark.n, mark.words)}, ${clock(mark.place.at)}`}
                            title={mark.words || undefined}
                            onClick={() => layer.press(mark.key)}
                        >
                            {mark.n}
                        </button>
                    );
                })}
            </div>
            <time class="is-long">{clock(long)}</time>
            {after}
        </div>
    );
}

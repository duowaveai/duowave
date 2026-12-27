// Spots on a picture: a press is a point, a frame drawn around is a part. It lies over a photo, a film's frame and each
// page of a PDF.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { spotOf, type SpotPlace } from '../model';
import { GHOST, allOf, isNow, type Layer } from './layer';

/** A move longer than this draws a frame, px. */
const MOVED = 6;
const percent = (share: number): string => `${share * 100}%`;

/** `page`: only its spots, and a new one is on it. `pick` gives the spot; none: the layer takes it as it is. */
export function Spots({ layer, page, pick, children }: { layer: Layer; page?: number; pick?: (spot: SpotPlace) => void; children?: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    const from = useRef<{ x: number; y: number } | null>(null);
    const [drawn, setDrawn] = useState<SpotPlace | null>(null);
    const at = (event: PointerEvent) => {
        const seen = box.current!.getBoundingClientRect();
        const share = (value: number) => Math.min(Math.max(value, 0), 1);
        return { x: share((event.clientX - seen.left) / seen.width), y: share((event.clientY - seen.top) / seen.height) };
    };
    const frame = (event: PointerEvent): SpotPlace | null => {
        const start = from.current;
        const seen = box.current?.getBoundingClientRect();
        if (!start || !seen) return null;
        const end = at(event);
        const [w, h] = [Math.abs(end.x - start.x), Math.abs(end.y - start.y)];
        if (w * seen.width < MOVED || h * seen.height < MOVED) return null;
        return { x: Math.min(start.x, end.x), y: Math.min(start.y, end.y), w, h };
    };
    const shows = allOf(layer).flatMap((mark) => {
        const spot = spotOf(mark.place);
        return spot && (page === undefined || spot.page === page) ? [{ mark, spot }] : [];
    });
    const looked = shows.find(({ mark }) => isNow(layer, mark.key) && mark.key !== GHOST)?.mark.key;
    // The one looked at comes into sight on a long PDF.
    useEffect(() => {
        if (looked) box.current?.querySelector('[data-now]')?.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }, [looked, layer.looked]);
    return (
        <div
            ref={box}
            class={`k-mk-spots${layer.on ? ' is-on' : ''}`}
            onPointerDown={(event) => {
                if (!layer.on || event.button || (event.target as Element).closest('button')) return;
                from.current = at(event);
                box.current?.setPointerCapture(event.pointerId);
            }}
            onPointerMove={(event) => from.current && setDrawn(frame(event))}
            onPointerUp={(event) => {
                if (!from.current) return;
                const spot = frame(event) ?? from.current;
                from.current = null;
                setDrawn(null);
                (pick ?? layer.pick)(page === undefined ? spot : { ...spot, page });
            }}
            onPointerCancel={() => {
                from.current = null;
                setDrawn(null);
            }}
        >
            {children}
            {drawn && <Frame spot={drawn} now />}
            {!drawn &&
                shows.map(({ mark, spot }) => {
                    const now = isNow(layer, mark.key);
                    const press = () => mark.key !== GHOST && layer.press(mark.key);
                    const label = mark.n > 0 ? tr.marks.mark(mark.n, mark.words) : tr.marks.fresh;
                    return spot.w !== undefined ? (
                        <Frame key={mark.key} spot={spot} now={now} n={mark.n} label={label} press={press} />
                    ) : (
                        <button key={mark.key} type="button" class={`k-mk-pin${now ? ' is-now' : ''}`} data-now={now || undefined} style={{ left: percent(spot.x), top: percent(spot.y) }} aria-label={label} title={mark.words || undefined} onClick={press}>
                            <i>{mark.n || ''}</i>
                        </button>
                    );
                })}
        </div>
    );
}

function Frame({ spot, now, n, label, press }: { spot: SpotPlace; now?: boolean; n?: number; label?: string; press?: () => void }) {
    // A frame near the edge keeps its number inside.
    const edge = spot.x < 0.05 || spot.y < 0.05;
    return (
        <div class={`k-mk-area${now ? ' is-now' : ''}${edge ? ' is-edge' : ''}`} data-now={now || undefined} style={{ left: percent(spot.x), top: percent(spot.y), width: percent(spot.w ?? 0), height: percent(spot.h ?? 0) }}>
            {!!n && (
                <button type="button" aria-label={label} onClick={press}>
                    {n}
                </button>
            )}
        </div>
    );
}

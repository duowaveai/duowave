// A picture with its marks: whole in its place, or as wide as the room when it is long (a first page).

import { useEffect, useRef, useState } from 'preact/hooks';

import { spotOf, type MarkPlace } from '../model';
import type { Layer } from './layer';
import { shotFrom } from './shot';
import { Spots } from './spots';

const hasSpot = (place: MarkPlace): boolean => !!spotOf(place);

export function MarkedPicture({ url, title, layer, long }: { url: string; title: string; layer: Layer; long?: boolean }) {
    const picture = useRef<HTMLImageElement>(null);
    const [shape, setShape] = useState(0);
    // Those kept from before the window closed get their small pictures anew.
    const bare = shape > 0 ? layer.bare(hasSpot) : [];
    useEffect(() => {
        const drawn = picture.current;
        if (!drawn) return;
        for (const draft of bare) void shotFrom(drawn, spotOf(draft.place)).then((shot) => shot && layer.give(draft.key, shot));
    }, [bare.map((draft) => draft.key).join()]);
    return (
        <div class={`k-mk-photo${long ? ' is-long' : ''}`}>
            <div class="k-mk-canvas" style={{ '--shape': `${shape || 1.5}`, visibility: shape ? undefined : 'hidden' }}>
                <img ref={picture} src={url} alt={title} draggable={false} onLoad={({ currentTarget: { naturalWidth, naturalHeight } }) => setShape(naturalWidth / Math.max(1, naturalHeight))} />
                <Spots layer={layer} pick={(spot) => layer.pick(spot, picture.current ? shotFrom(picture.current, spot) : undefined)} />
            </div>
        </div>
    );
}

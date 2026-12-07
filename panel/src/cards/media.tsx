// Pictures, 3D models and files of a card in the panel (parts.tsx, `CardMedia`): through the media engine, keyed for
// the app whose card it is. An app's window draws the same parts with its own bridge (frame/sdk.tsx).

import { tr } from '../i18n';
import { useMediaSrc } from '../media/links';
import { Model3D } from '../media/model3d';
import { openMedia } from '../media/viewer';
import { FilePart } from './file-part';
import type { CardData, CardMedia, PictureRef } from './parts';

/**
 * The app a card's file or picture is asked for: a card of the chat and of «Сейчас» (`app="client"`) is the person's
 * own, so they are asked as the person (a work's files, `files/work/…`, open by the chat's right).
 */
export const askerOf = (app: string): string | undefined => (app === 'client' ? undefined : app);

/** Where a picture lies: the home's address as it is, the app's own name in the app's folder. */
const targetOf = (app: string, picture: PictureRef | undefined): string | null =>
    picture?.address ?? (picture?.name ? `files/app/${app}/${picture.name}` : null);

function Picture({ app, picture }: { app: string; picture: PictureRef & { caption?: string } }) {
    // The media engine's key (gateway/media), as the app for whoever looks: a picture of the home folder made small (its
    // link holds), the app's own picture as it is. Not there (an app that named a file it never downloaded) or not
    // given: said, not an empty space.
    const { src: url, failed: missing, retry } = useMediaSrc(targetOf(app, picture), { app, size: picture.address ? 960 : undefined });
    return (
        <figure class="k-cards-picture">
            {url && <img src={url} alt={picture.caption ?? ''} onError={retry} />}
            {missing && (
                <p class="k-small k-cards-missing" role="status">
                    {tr.cards.pictureMissing(picture.name)}
                </p>
            )}
            {picture.caption && <figcaption class="k-small">{picture.caption}</figcaption>}
        </figure>
    );
}

/** A small picture of a thing or a feed entry; none loaded, an empty tile. */
function Thumb({ app, picture, size, class: cls }: { app: string; picture: PictureRef; size: number; class: string }) {
    const { src, retry } = useMediaSrc(targetOf(app, picture), { app: askerOf(app), size });
    return <span class={cls}>{src && <img src={src} alt="" loading="lazy" onError={retry} />}</span>;
}

/** The part `model3d`: the model turns in the card, «⤢» opens it in the panel's viewer. Keyed as the picture is. */
function Model({ app, part }: { app: string; part: NonNullable<CardData['model3d']> }) {
    const target = targetOf(app, part);
    const { src } = useMediaSrc(target, { app });
    const { src: poster } = useMediaSrc(targetOf(app, part.poster), { app, size: part.poster?.address ? 960 : undefined });
    const expand = target ? () => void openMedia([{ address: target, title: part.caption }], { app }).catch(() => {}) : undefined;
    return <Model3D src={src} poster={poster} caption={part.caption} onExpand={expand} />;
}

const made = new Map<string, CardMedia>();

/** The panel's media of one app's cards; the same object for the same app, so its parts keep their state. */
export function panelMedia(app: string): CardMedia {
    let media = made.get(app);
    if (!media) {
        media = {
            Picture: ({ picture }) => <Picture app={app} picture={picture} />,
            Thumb: ({ picture, size, class: cls }) => <Thumb app={app} picture={picture} size={size} class={cls} />,
            Model: ({ part }) => <Model app={app} part={part} />,
            File: ({ file }) => <FilePart file={file} asker={askerOf(app)} />,
        };
        made.set(app, media);
    }
    return media;
}

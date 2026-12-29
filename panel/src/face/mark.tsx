// The mark of the character who answers now: its own picture when its package has one, else DiVi's mark (owner's hand
// check 01.12: «ГЛаДОС» answered under DiVi's eyes on top and in the chat). Used on top, in the character's panel and
// at every answer in the chat.

import { can } from '../api';
import { Mark } from '../kit/frame';
import { useMedia } from '../ui/media';
import { useFaceAvatar, useFaceLook } from './state';
import '../kit/areas/face.css';

export function CharacterMark({ size, live, listening }: { size: number; live?: boolean; listening?: boolean }) {
    const avatar = useFaceAvatar(can('station.view'));
    const look = useFaceLook(can('station.view'));
    const sign = look?.mark?.url;
    const { src, coming } = useMedia(sign ?? avatar);
    const box = { width: `${size}px`, height: `${size}px` };
    // Its picture is on the way: an empty place for a moment, not DiVi's face in it.
    if (!src && !coming) return <Mark size={size} live={live} listening={listening} />;
    // A set's own mark is see-through: it stands as it is, without a round plate under it.
    return (
        <span class={`k-char-mark${sign ? ' is-look' : ''}${listening ? ' is-listening' : ''}`} style={box} aria-hidden="true">
            {src && <img src={src} alt="" />}
        </span>
    );
}

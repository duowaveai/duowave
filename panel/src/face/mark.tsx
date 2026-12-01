// The mark of the character who answers now: its own picture when its package has one, else DiVi's mark (owner's hand
// check 01.12: «ГЛаДОС» answered under DiVi's eyes on top and in the chat). Used on top, in the character's panel and
// at every answer in the chat.

import { can } from '../api';
import { Mark } from '../kit/frame';
import { useMediaUrl } from '../ui/media';
import { useFaceAvatar } from './state';
import '../kit/areas/face.css';

export function CharacterMark({ size, live, listening }: { size: number; live?: boolean; listening?: boolean }) {
    const avatar = useFaceAvatar(can('station.view'));
    const url = useMediaUrl(avatar);
    if (!url) return <Mark size={size} live={live} listening={listening} />;
    return (
        <span class={`k-char-mark${listening ? ' is-listening' : ''}`} style={{ width: `${size}px`, height: `${size}px` }} aria-hidden="true">
            <img src={url} alt="" />
        </span>
    );
}

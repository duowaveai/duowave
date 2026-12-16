// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const tl: PartialTranslation<typeof ru> = {
    viewerLabel: 'Viewer',
    close: 'Isara',
    previous: 'Bumalik',
    next: 'Susunod',
    counter: (n: number, of: number) => `${n} sa ${of}`,
    fullscreen: 'Full screen',
    share: 'I-share',
    original: 'I-download ang orihinal',
    opening: 'Binubuksan…',
    notShown: 'Hindi ipinapakita ng browser ang file na ito, pero pwede mo itong i-download.',
    notPlayed: 'Hindi pine-play ng browser ang file na ito, pero pwede mo itong i-download.',
    failed: 'hindi nabuksan',
    noViewer: 'wala rito ang viewer ng Panel',
    nothing: 'waling ipapakita',
    ownPath: 'kailangan ng path sa file ng sariling folder nito, halimbawa episodes/01.mp4',
    draftNoFolder: 'walang sariling folder ang draft',
    model3d: '3D model',
    model3dHint: 'I-ikot gamit ang daliri o mouse, i-zoom gamit ang dalawang daliri o ang wheel',
    model3dLoading: 'Nilo-load ang model…',
    model3dFailed: 'Hindi nabuksan ang model',
    model3dTooBig: 'Lampas 20 MB ang model: hindi ito maiikot dito',
    model3dNoGl: 'Hindi nagre-render ng 3D dito',
    model3dFile: 'File ito para sa pag-print o ibang 3D program: pwede mo itong i-download.',
};

export default tl;

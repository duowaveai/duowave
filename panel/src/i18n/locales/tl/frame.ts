// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const tl: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Window: nag-crash ang App',
    appCrashed: 'Nag-crash ang window ng App:',
    moduleNotHere: 'hindi galing sa Hub na ito ang module',
    noPlugin: 'walang plugin na ina-export ang module: export default definePlugin({…})',
    noPart: (part: string) => `wala ang “${part}” sa App`,
    failed: 'hindi umobra',
    noTask: 'walang task',
    midiTooBig: 'Lampas 256 KB ang file — hindi simpleng melody.',
    probeSilent: (id: string) => `hindi sumagot ang window ng App ${id}`,
    frameTitle: (id: string) => `Window ng App ${id}`,
    reloadedItself: 'nag-reload ang window mag-isa — sarado na',
    notAFile: 'hindi file',
    asks: (id: string, title: string) => `Nagtatanong ang “${id}”: ${title}`,
    didNotOpen: 'Hindi nag-open ang window:',
    tileFailed: 'Hindi nag-open',
};

export default tl;

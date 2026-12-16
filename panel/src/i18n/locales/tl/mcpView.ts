// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const tl: PartialTranslation<typeof ru> = {
    closed: 'Sara ang window',
    stopped: 'Masyadong madalas sumulat ang window, kaya pinatigil ito.',
    failed: (why: string) => `Hindi nabuksan ang window. ${why}`,
    fullscreen: 'Full screen',
    inline: 'Labas sa full screen',
    close: 'Isara ang window',
    frameTitle: (tool: string, server: string) => `Window “${tool}”, server “${server}”`,
    asked: (list: string) => `Kailangan ng window ng mga address pa: ${list}. Maaari mong payagan ang mga ito sa “Mga Koneksyon”.`,
    callTitle: 'Humingi ang window na patakbuhin ang isang tool',
    callOk: 'Patakbuhin',
    messageTitle: 'Gustong sumulat ng window sa usapan',
    messageOk: 'Ipadala',
    linkTitle: 'Buksan ang link?',
    linkText: (server: string, url: string) => `Binubuksan ng window ng “${server}” ang ${url}`,
    linkOk: 'Buksan',
    declined: 'Hindi sumang-ayon ang tao.',
    appFrameTitle: (title: string) => `Window ng “${title}”`,
    appFailed: (why: string) => `Hindi nabuksan ang window: ${why}`,
    appNoResources: 'Hindi nagbabasa ng resources ang window ng App. Kunin ang data gamit ang function ng App.',
    appFileTooBig: 'Masyadong malaki ang larawan para sa window.',
};

export default tl;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const hi: PartialTranslation<typeof ru> = {
    tabsLabel: 'ऐप के सेक्शन',
    tabMine: 'मेरे ऐप',
    tabConnections: 'कनेक्शन',
    fromApps: 'ऐप से',
    back: 'ऐप',
    workshop: 'वर्कशॉप',
    contributedFailed: (title: string, plugin: string) =>
        `“${title}” नहीं खुला — “${plugin}” ऐप में कोई गड़बड़ी है (पूरी जानकारी ब्राउज़र कंसोल में). बाकी ऐप ठीक चल रहे हैं।`,
    placeFromApp: 'ऐप से',
    unsupportedTitle: 'अभी यह नहीं चलता',
    teach: 'सिखाएँ',
};

export default hi;

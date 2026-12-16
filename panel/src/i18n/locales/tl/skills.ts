// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const tl: PartialTranslation<typeof ru> = {
    tabsLabel: 'Mga seksyon ng App',
    tabMine: 'Mga App ko',
    tabConnections: 'Mga Koneksyon',
    fromApps: 'Mula sa mga App',
    back: 'Mga App',
    workshop: 'Workshop',
    contributedFailed: (title: string, plugin: string) =>
        `Hindi nabuksan ang “${title}”: may error ang App na “${plugin}” (mga detalye sa console ng browser). Gumagana ang ibang mga App.`,
    placeFromApp: 'mula sa App',
    unsupportedTitle: 'Hindi pa supported',
    teach: 'Turuan',
};

export default tl;

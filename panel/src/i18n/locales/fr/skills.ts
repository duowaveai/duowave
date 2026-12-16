// French: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const fr: PartialTranslation<typeof ru> = {
    tabsLabel: 'Sections de l’application',
    tabMine: 'Mes applications',
    tabConnections: 'Connexions',
    fromApps: 'Depuis les applications',
    back: 'Applications',
    workshop: 'Atelier',
    contributedFailed: (title: string, plugin: string) =>
        `« ${title} » ne s’est pas ouvert : l’application « ${plugin} » a une erreur (détails dans la console du navigateur). Les autres applications fonctionnent.`,
    placeFromApp: 'depuis l’application',
    unsupportedTitle: 'Pas encore pris en charge',
    teach: 'Apprendre',
};

export default fr;

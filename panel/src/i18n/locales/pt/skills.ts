// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const words: PartialTranslation<typeof ru> = {
    tabsLabel: 'Seções do app',
    tabMine: 'Meus',
    tabConnections: 'Conexões',
    fromApps: 'De apps',
    back: 'Apps',
    workshop: 'Oficina',
    contributedFailed: (title: string, plugin: string) =>
        `“${title}” não abriu: o app “${plugin}” tem um erro (detalhes no console do navegador). Os outros apps funcionam.`,
    placeFromApp: 'do app',
    unsupportedTitle: 'Ainda não suportado',
    teach: 'Ensinar',
};

export default words;

// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const words: PartialTranslation<typeof ru> = {
    tabsLabel: 'Розділи додатка',
    tabMine: 'Мої',
    tabConnections: 'Підключення',
    fromApps: 'Від додатків',
    back: 'Додатки',
    workshop: 'Майстерня',
    contributedFailed: (title: string, plugin: string) =>
        `«${title}» не відкрилося — помилка в додатку «${plugin}» (подробиці в консолі браузера). Інші додатки працюють.`,
    placeFromApp: 'від додатка',
    unsupportedTitle: 'Ще не вміємо',
    teach: 'Навчити',
};

export default words;

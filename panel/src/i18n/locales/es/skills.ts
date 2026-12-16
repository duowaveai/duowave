// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const es: PartialTranslation<typeof ru> = {
    tabsLabel: 'Secciones de la app',
    tabMine: 'Mis apps',
    tabConnections: 'Conexiones',
    fromApps: 'De apps',
    back: 'Apps',
    workshop: 'Taller',
    contributedFailed: (title: string, plugin: string) =>
        `«${title}» no se abrió: la app «${plugin}» tiene un error (detalles en la consola del navegador). Las demás apps funcionan.`,
    placeFromApp: 'de la app',
    unsupportedTitle: 'Aún no es compatible',
    teach: 'Enseñar',
};

export default es;

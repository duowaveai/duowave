// French: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const fr: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Fenêtre : l’application a planté',
    appCrashed: 'La fenêtre de l’application a planté :',
    moduleNotHere: 'le module ne vient pas de ce hub',
    noPlugin: 'le module n’exporte aucun plugin : export default definePlugin({…})',
    noPart: (part: string) => `l’application n’a pas de « ${part} »`,
    failed: 'cela n’a pas fonctionné',
    noTask: 'aucune tâche',
    midiTooBig: 'Le fichier dépasse 256 Ko — ce n’est pas une simple mélodie.',
    probeSilent: (id: string) => `la fenêtre de l’application ${id} n’a pas répondu`,
    frameTitle: (id: string) => `Fenêtre de l’application ${id}`,
    reloadedItself: 'la fenêtre s’est rechargée toute seule — fermée',
    notAFile: 'pas un fichier',
    asks: (id: string, title: string) => `« ${id} » demande : ${title}`,
    didNotOpen: 'La fenêtre ne s’est pas ouverte :',
    tileFailed: 'Ne s’est pas ouverte',
};

export default fr;

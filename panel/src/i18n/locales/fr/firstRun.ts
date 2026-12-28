// French: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const fr: PartialTranslation<typeof ru> = {
    title: (name: string) => `DuoWave fonctionne déjà sur l’enceinte « ${name} »`,
    about: 'L’enceinte répond toute seule, même quand l’ordinateur dort. Cet ordinateur peut l’aider pendant qu’il est allumé : reconnaître la parole, lire les réponses, prendre en charge les tâches lourdes, garder des copies des paramètres. Vous pouvez déplacer DuoWave sur l’ordinateur plus tard : « Paramètres » → « Appareils » → « Quel appareil est le principal ».',
    help: 'L’ordinateur comme Turbo de l’enceinte',
    moreStations: (names: string) => `Autres enceintes avec DuoWave : ${names}.`,
};

export default fr;

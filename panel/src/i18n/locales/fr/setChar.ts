// French: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const fr: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'Habituel',
        shorter: 'Plus court',
        longer: 'Plus de détails',
        jokes: 'Avec humour',
        stricter: 'Plus strict',
    },
    mannersNote: 'Un bouton règle d’un coup les trois réglages ci-dessous. Chacun peut aussi être modifié séparément.',
    path: 'Chemin',
    allTitle: 'Tous les personnages',
    allLead: 'Qui peut répondre. Celui choisi répond à partir de la question suivante.',
};

export default fr;

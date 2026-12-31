// German: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const de: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'Üblich',
        shorter: 'Kürzer',
        longer: 'Ausführlicher',
        jokes: 'Mit Witzen',
        stricter: 'Strenger',
    },
    mannersNote: 'Ein Klick setzt die drei Einstellungen darunter auf einmal. Jede davon lässt sich auch einzeln ändern.',
    path: 'Pfad',
    allTitle: 'Alle Charaktere',
    allLead: 'Wer antworten kann. Der Gewählte antwortet ab der nächsten Frage.',
};

export default de;

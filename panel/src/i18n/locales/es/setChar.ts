// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const es: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'Normal',
        shorter: 'Más corto',
        longer: 'Más detalle',
        jokes: 'Con chistes',
        stricter: 'Más estricto',
    },
    mannersNote: 'Un botón cambia a la vez los tres ajustes de abajo. Cualquiera se puede cambiar por separado.',
    path: 'Ruta',
    allTitle: 'Todos los personajes',
    allLead: 'Quién puede responder. El elegido responde a partir de la siguiente pregunta.',
};

export default es;

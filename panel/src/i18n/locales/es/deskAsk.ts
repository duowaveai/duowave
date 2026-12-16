// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const es: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Has preguntado por «${title}» ${times === 2 ? 'dos veces' : 'varias veces'}. ¿Lo ponemos en el inicio?`,
    put: 'Ponlo ahí',
    no: 'No, gracias',
};

export default es;

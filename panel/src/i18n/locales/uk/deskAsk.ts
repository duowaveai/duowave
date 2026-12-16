// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const uk: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Ви ${times === 2 ? 'двічі' : 'не раз'} питали про «${title}». Поставити на головний екран?`,
    put: 'Поставити',
    no: 'Не треба',
};

export default uk;

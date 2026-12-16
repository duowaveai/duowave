// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const bn: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `আপনি “${title}” সম্পর্কে ${times === 2 ? 'দুবার' : 'কয়েকবার'} জিজ্ঞেস করেছেন। ডেস্কটপে রাখবেন?`,
    put: 'রাখুন',
    no: 'না, থাক',
};

export default bn;

// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const ur: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `آپ نے ”${title}“ کے بارے میں ${times === 2 ? 'دو بار' : 'کئی بار'} پوچھا۔ اسے ڈیسک پر رکھ دیں؟`,
    put: 'رکھ دیں',
    no: 'نہیں، شکریہ',
};

export default ur;

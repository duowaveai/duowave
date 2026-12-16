// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const id: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Anda bertanya tentang “${title}” ${times === 2 ? 'dua kali' : 'beberapa kali'}. Pasang di layar utama?`,
    put: 'Pasang di sana',
    no: 'Tidak, terima kasih',
};

export default id;

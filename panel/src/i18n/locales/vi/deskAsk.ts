// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const vi: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Bạn đã hỏi về “${title}” ${times === 2 ? 'hai lần' : 'vài lần'}. Đưa lên Màn hình chính?`,
    put: 'Đưa lên đó',
    no: 'Thôi khỏi',
};

export default vi;

// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const tl: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Nagtanong ka tungkol sa “${title}” ${times === 2 ? 'nang dalawang beses' : 'nang ilang beses'}. Ilagay sa Desk?`,
    put: 'Ilagay doon',
    no: 'Salamat na lang, hindi',
};

export default tl;

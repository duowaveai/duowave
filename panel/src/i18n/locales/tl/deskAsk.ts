// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const tl: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Nagtanong ka tungkol sa “${title}” nang ${times === 2 ? 'dalawang beses' : 'ilang beses'}. Ilagay sa Desktop?`,
    put: 'Ilagay doon',
    no: 'Salamat na lang, hindi',
};

export default tl;

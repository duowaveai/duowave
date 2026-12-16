// French: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const fr: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Vous avez demandé ${times === 2 ? 'deux fois' : 'plusieurs fois'} des nouvelles de « ${title} ». Le mettre sur le bureau ?`,
    put: 'Le mettre',
    no: 'Non merci',
};

export default fr;

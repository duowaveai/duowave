// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const pt: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Você perguntou sobre “${title}” ${times === 2 ? 'duas vezes' : 'várias vezes'}. Colocar no início?`,
    put: 'Colocar lá',
    no: 'Não, obrigado',
};

export default pt;

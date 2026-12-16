// German: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const de: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `Sie haben ${times === 2 ? 'zweimal' : 'mehrmals'} nach „${title}“ gefragt. Auf den Startbildschirm setzen?`,
    put: 'Ja, darauf setzen',
    no: 'Nein danke',
};

export default de;

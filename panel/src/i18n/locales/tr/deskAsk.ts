// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/deskAsk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/deskAsk';

const tr: PartialTranslation<typeof ru> = {
    asked: (title: string, times: number) => `“${title}” hakkında ${times === 2 ? 'iki kez' : 'birkaç kez'} sordunuz. Ana ekrana koyayım mı?`,
    put: 'Koyun',
    no: 'Gerek yok, teşekkürler',
};

export default tr;

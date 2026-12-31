// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const tr: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'Normal',
        shorter: 'Daha kısa',
        longer: 'Daha ayrıntılı',
        jokes: 'Şakalı',
        stricter: 'Daha sıkı',
    },
    mannersNote: 'Bir düğme aşağıdaki üç ayarı birden değiştirir. Her biri ayrı ayrı da değiştirilebilir.',
    path: 'Yol',
    allTitle: 'Tüm karakterler',
    allLead: 'Kim cevap verebilir. Seçilen karakter bir sonraki sorudan itibaren cevap verir.',
};

export default tr;

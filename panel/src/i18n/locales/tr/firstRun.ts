// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const tr: PartialTranslation<typeof ru> = {
    title: (name: string) => `${name} adlı Hoparlörde DuoWave zaten çalışıyor`,
    about: 'Hoparlör, bilgisayar uyurken bile kendi başına yanıt verir. Bu bilgisayar, açıkken ona yardımcı olabilir: konuşmayı tanır, yanıtları seslendirir, ağır işleri üstlenir, Ayarlar yedeklerini saklar. DuoWave\'i sonra bilgisayara taşıyabilirsiniz: “Ayarlar” → “Cihazlar” → “Hangi cihaz ana cihaz”.',
    help: 'Bilgisayar, Hoparlörün Turbo\'su',
    moreStations: (names: string) => `DuoWave olan başka Hoparlörler: ${names}.`,
};

export default tr;

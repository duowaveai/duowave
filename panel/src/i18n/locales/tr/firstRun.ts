// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const tr: PartialTranslation<typeof ru> = {
    title: (name: string) => `${name} adlı Hoparlörde DuoWave zaten çalışıyor`,
    about: 'Hoparlör, bilgisayar uyurken bile kendi başına yanıt verir. Bu bilgisayar, açıkken ona yardımcı olabilir: konuşmayı tanır, yanıtları seslendirir, ağır işleri üstlenir, Ayarlar yedeklerini saklar. DuoWave\'i sonra bilgisayara taşıyabilirsiniz: “Ayarlar” → hoparlörün sayfası → “Başka bir hub seç”.',
    about__mac: 'Hoparlör, Mac uyurken bile kendi başına yanıt verir. Bu Mac, açıkken ona yardımcı olabilir: konuşmayı tanır, yanıtları seslendirir, ağır işleri üstlenir, Ayarlar yedeklerini saklar. DuoWave\'i sonra Mac’e taşıyabilirsiniz: “Ayarlar” → hoparlörün sayfası → “Başka bir hub seç”.',
    help: 'Bilgisayar, Hoparlörün Turbo\'su',
    help__mac: 'Mac, Hoparlörün Turbo\'su',
    moreStations: (names: string) => `DuoWave olan başka Hoparlörler: ${names}.`,
};

export default tr;

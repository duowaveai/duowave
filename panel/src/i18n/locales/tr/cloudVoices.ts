// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const tr: PartialTranslation<typeof ru> = {
    title: 'Bulut sesler',
    forApps: 'uygulamalar için',
    intro: 'Uygulamalar repliklerini bilgisayarın sesleriyle, anahtar varsa bulut sesleriyle de söyler. Repliklerin metni sağlayıcıya gider ve tarifinizi harcar; bu yüzden her uygulama önce sizin «evet»inizi ister.',
    keySet: (hint: string) => `anahtar …${hint}`,
    noKey: 'anahtar yok',
    cloud: 'bulut',
    paid: 'ücretli',
    connected: 'bağlı',
    check: 'Kontrol et',
    works: (voices: number) => `Çalışıyor. Sesler: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${limit} ${unit} içinden ${left} kaldı${tier ? `, tarif ${tier}` : ''}`,
    newKey: 'Yeni anahtar',
    keyOf: (title: string) => `${title} anahtarı`,
    save: 'Kaydet',
    removeKey: 'Anahtarı kaldır',
    whereKey: 'Anahtar nereden alınır',
    keyByPeople: 'Anahtarı bağlantı yetkisi olan biri yapıştırır.',
    removeTitle: (title: string) => `${title} anahtarı kaldırılsın mı?`,
    removeText: 'Uygulamalar onun sesleriyle konuşmayı bırakır.',
    remove: 'Kaldır',
    removed: 'Anahtar kaldırıldı.',
};

export default tr;

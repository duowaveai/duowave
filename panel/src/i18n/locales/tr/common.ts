// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const tr: PartialTranslation<typeof ru> = {
    save: 'Kaydet',
    cancel: 'Vazgeç',
    close: 'Kapat',
    delete: 'Sil',
    remove: 'Kaldır',
    add: 'Ekle',
    edit: 'Düzenle',
    retry: 'Yeniden dene',
    back: 'Geri',
    next: 'İleri',
    done: 'Bitti',
    yes: 'Evet',
    no: 'Hayır',
    ok: 'Tamam',
    on: 'Açık',
    off: 'Kapalı',
    enable: 'Aç',
    disable: 'Kapat',
    loading: 'Yükleniyor…',
    wait: 'Bir dakika…',
    saved: 'Kaydedildi',
    error: 'Hata',
    errorCode: (status: number) => `Hata ${status}`,
    gatewayUnavailable: "Hub'a ulaşılamıyor — lütfen yeniden deneyin.",
    notFromGateway: 'Dosya Hubdan gelmiyor',
    stationAnswersAgain: 'Hoparlör yeniden yanıt veriyor — lütfen yeniden deneyin.',
    more: 'Daha fazla',
    show: 'Göster',
    hide: 'Gizle',
    open: 'Aç',
    copy: 'Kopyala',
    copied: 'Kopyalandı',
    search: 'Ara',
    nothingFound: 'Sonuç bulunamadı',
    language: 'Dil',
    minutes: (n: number) => `${n} ${plural(n, { one: 'dakika', other: 'dakika' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'saniye', other: 'saniye' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'saat', other: 'saat' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'gün', other: 'gün' })}`,
};

export default tr;

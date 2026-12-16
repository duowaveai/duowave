// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const tr: PartialTranslation<typeof ru> = {
    closed: 'Pencere kapandı',
    stopped: 'Pencere çok sık yazdı, bu yüzden durduruldu.',
    failed: (why: string) => `Pencere açılmadı. ${why}`,
    fullscreen: 'Tam ekran',
    inline: 'Tam ekrandan çık',
    close: 'Pencereyi kapat',
    frameTitle: (tool: string, server: string) => `“${tool}” penceresi, sunucu “${server}”`,
    asked: (list: string) => `Pencerenin daha fazla adrese ihtiyacı var: ${list}. Bunlara “Bağlantılar” bölümünden izin verebilirsiniz.`,
    callTitle: 'Pencere bir araç çalıştırmak istiyor',
    callOk: 'Çalıştır',
    messageTitle: 'Pencere sohbete yazmak istiyor',
    messageOk: 'Gönder',
    linkTitle: 'Bağlantı açılsın mı?',
    linkText: (server: string, url: string) => `“${server}” penceresi ${url} adresini açıyor`,
    linkOk: 'Aç',
    declined: 'Kişi onaylamadı.',
    appFrameTitle: (title: string) => `“${title}” penceresi`,
    appFailed: (why: string) => `Pencere açılmadı: ${why}`,
    appNoResources: 'Uygulama penceresi kaynakları okuyamaz. Verileri bir uygulama işleviyle alın.',
    appFileTooBig: 'Resim pencere için çok büyük.',
};

export default tr;

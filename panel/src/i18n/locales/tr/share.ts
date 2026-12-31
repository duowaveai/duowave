// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const tr: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'uygulamanın bağlantılarına evin sahibi izin verir',
    cannotAsk: 'Panel soramıyor',
    badSender: 'from: person veya app/<id>',
    cannotShare: 'Panel «Paylaş»ı gösteremiyor',
    fileNotHouse: 'dosya, Ev klasörlerinde bir adres olmalı: files/…',
    nothingToSend: 'gönderilecek bir şey yok: adres veya metin gerekli',
    cannotRecord: 'Panel kaydedemiyor',
    folderNotHouse: 'klasör, Ev klasörlerinde bir adres olmalı: files/…',
    recordCancelled: 'kayıt iptal edildi',
    recordBusy: 'zaten bir kayıt sürüyor',
    draftNoShare: 'taslak göndermez',
    draftNoFolder: 'taslağın kendi klasörü yoktur',
    draftSettings: 'taslağın ayarları atölyede değiştirilir',
    settingsAdminOnly: 'uygulamanın ayarlarını evin sahibi değiştirir',
    title: 'Paylaş',
    textOnly: 'metin',
    fileNotReady: (why: string) => `Dosya hazır değil: ${why}`,
    menuFailed: (why: string) => `Menü açılmadı: ${why}`,
    savedToVideos: (name: string) => `«Videolar»a kaydedildi: ${name}`,
    downloaded: 'İndirildi',
    textCopied: 'Metin kopyalandı',
    copyRefused: 'Tarayıcı kopyaya izin vermedi. Metni seçip kendiniz kopyalayın.',
    pageOpened: (title: string, fromApp: boolean) =>
        `«${title}» sayfası yeni sekmede açıldı: dosyayı oradan seçin ${fromApp ? '«Videolar» veya indirmeler klasöründen' : 'kendi klasörünüzden'}.`,
    sent: (title: string) => `Gönderildi: ${title}`,
    done: 'Bitti',
    sendMenu: 'Gönder…',
    saveToVideos: '«Videolar»a kaydet',
    download: 'İndir',
    copyText: 'Metni kopyala',
    sending: 'Gönderiliyor…',
    gatewaySendsTitle: 'DuoWave gönderir',
    pagesTitle: 'Platformlar, dosyayı kendiniz yükleyin',
    send: 'Gönder',
    openPage: 'Aç',
    recordTitle: 'Kendi sesinizle kaydedin',
    upTo: (seconds: number) => `en fazla ${seconds} sn`,
    saving: 'Kaydediliyor…',
    record: 'Kaydet',
    stop: (seconds: number) => `Durdur · ${seconds} sn`,
    cancel: 'İptal',
    micToApp: 'Mikrofonu Panel açar, Uygulamanın penceresi ona ulaşamaz. Kayıt Uygulamanın klasörüne gider.',
    intoFolder: (name: string) => `Kayıt «${name}» klasörüne gider.`,
    asks: (title: string) => `«${title}» şunu istiyor`,
    once: 'Bir kez yanıtlayın, bir daha soru sorulmaz. Bunu Uygulamanın «Bağlantılar»ında değiştirebilirsiniz.',
    allowAll: 'Hepsine izin ver',
    notNow: 'Şimdi değil',
    leavesHouseShort: 'Evden dışarı çıkarır',
};

export default tr;

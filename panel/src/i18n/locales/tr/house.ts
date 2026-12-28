// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const words: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `“${name}” engellensin mi?`,
    blockText: 'Siz yeniden izin verene kadar yanıt vermeyi bırakır.',
    blockOk: 'Engelle',
    addressUnknown: 'adres bilinmiyor',
    lastSeen: (address, ago) => `${address} · ${ago} görüldü`,
    feedNoAnswer: (error) => `Yayın akışı yanıt vermedi: ${error}`,
    latestInstalled: 'En son sürüm kurulu.',
    installTitle: (version) => `${version} sürümü kurulsun mu?`,
    installTextStation: 'DuoWave yeniden başlayacak, Hoparlör kendi başına yeniden bağlanacak.',
    installTextDevice: 'DuoWave yeniden başlayacak, Panel onu kendi başına bekleyecek.',
    installTextFromComputer: 'Hoparlörü çalıştıran bilgisayar kurar: Ayarların bir kopyasını alır, yeni sürümü RAM’den dener ve DuoWave’i yeniden başlatır. Hoparlör kendi başına yeniden bağlanır.',
    fromComputerStarted: 'Bilgisayar Hoparlöre yeni sürümü kuruyor — yaklaşık bir dakika sürer.',
    installOk: 'Kur',
    updates: 'Güncellemeler',
    version: (version) => `sürüm ${version}`,
    urgent: 'Acil güncelleme',
    urgentText: 'Bu sürümdeki önemli bir şeyi düzeltir.',
    urgentAuto: 'DuoWave onu bir saat içinde kendi başına kurar; siz de şimdi kurabilirsiniz.',
    urgentManual: 'Onu en kısa sürede kurun.',
    availableVersion: 'Sürüm mevcut: ',
    noFeed: 'Yayın akışı ayarlanmamış: DuoWave güncellemeleri denetlemez.',
    checking: 'Yeni sürüm denetleniyor…',
    noNewVersions: (ago: string) => `Yeni sürüm yok, ${ago} kontrol edildi`,
    notChecked: 'Henüz denetlenmedi.',
    installing: 'Kuruluyor. DuoWave yeniden başlayacak ve birkaç saniye içinde geri dönecek.',
    trialTrying: (version, until) =>
        `${version} sürümü ${until} tarihine kadar Hoparlörün hafızasından deneniyor. Düşerse Hoparlör kendi başına öncekine döner.`,
    trialWaiting: (version) =>
        `${version} sürümü denemeyi geçti ve öncekinin yerine geçti: Hoparlör sustuğunda DuoWave birkaç saniyeliğine yeniden başlayacak.`,
    trialStuck: (version, why) => `${version} sürümü hafızadan çalışıyor ama henüz diske yazılmadı: ${why}`,
    trialAppsPaused: 'Deneme süresince Hoparlörün uygulamaları kapalı, kendi başlarına geri açılır.',
    check: 'Denetle',
    installingShort: 'Kuruluyor…',
    updateWindowTitle: (version: string) => `${version} sürümüne güncelleniyor`,
    updateWindowStarting: 'İndirme başlıyor…',
    updateWindowDownloaded: (done: string, total: string) => `${total} MB içinden ${done} MB indirildi`,
    updateWindowDownloadedSoFar: (done: string) => `${done} MB indirildi`,
    updateWindowInstalling: 'Yeni sürüm kuruluyor…',
    updateWindowRestarting: 'DuoWave yeniden başlıyor. Panel kendi başına geri döner.',
    updateWindowKeepOn: 'Bilgisayarı açık ve DuoWave’i çalışır tutun. Her şey hazır olduğunda Uygulama kendi başına yeniden başlar.',
    updateWindowHide: 'Gizle',
    updateWindowFailed: 'Güncelleme kurulamadı',
    updateWindowRetry: 'Yeniden dene',
    updateWindowDone: (version: string) => `Bitti: ${version} sürümü kurulu`,
    update: 'Güncelle',
    updateBoth: (version) => `Bilgisayarı ve Hoparlörü ${version} sürümüne güncelle`,
    installTextComputerFirst:
        'Bilgisayar Hoparlöre yalnızca kendi sürümünü kurar, o da bundan daha eski. Önce bu bilgisayardaki DuoWave güncellenir — yeniden başlar ve pencere yeniden açılır. Sonra bilgisayar yeni sürümü Hoparlöre kendi başına kurar: Ayarların bir kopyasını alır, RAM’den dener ve DuoWave’i yeniden başlatır. Başka bir şey basmanıza gerek yok.',
    computerFirstStarted: (version) => `Bu bilgisayardaki DuoWave güncelleniyor. ${version} çalıştığında Hoparlör kendi başına onu izler.`,
    followsComputer: (version) => `Hoparlör, bilgisayardan sonra ${version} sürümüne güncellenir — kendi başına, bilgisayar yeni sürümü çalıştırdığında.`,
    stationAhead: (station, computer) =>
        `Hoparlörde DuoWave ${station} çalışıyor, bu bilgisayardakinden (${computer}) daha yeni. Bilgisayardaki DuoWave’i güncelleyin.`,
    computerFailed: (error) => `Bilgisayar Hoparlörü güncelleyemedi: ${error}`,
    installTextOwn: 'Bu bilgisayardaki DuoWave yeniden başlar ve pencere yeniden açılır.',
    urgentByComputer: 'Hoparlörü çalıştıran bilgisayar onu çevrimiçi olduğunda kendi başına kurar; siz de şimdi kurabilirsiniz.',
    installAlone: 'Bilgisayarsız kur',
    installAloneTitle: (version) => `${version} bilgisayarsız kurulsun mu?`,
    installAloneText:
        'Hoparlörü genellikle onu çalıştıran bilgisayar günceller: Ayarların bir kopyasını alır ve kendi sürümünü kurar. O olmadan Hoparlör yeni sürümü kendi başına yayından indirir, imzasını doğrular ve RAM’den dener — düşerse Hoparlör öncekine döner. Bilgisayar geri döndüğünde ondaki DuoWave’i de güncelleyin.',
};

export default words;

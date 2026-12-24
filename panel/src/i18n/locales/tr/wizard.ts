// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const tr: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `${name} uygulamasını kur`,
    lead: 'Gerekli her şeyi kuracağım ve ne zaman çağırabileceğinizi söyleyeceğim.',
    what: 'Neler kurulacak',
    rights: 'Hepsine hemen izin verin',
    cancel: 'Şimdi değil',
    start: 'Hepsini kur',
    close: 'Kapat',
    hide: 'Gizle',
    retry: 'Yeniden dene',
    open: 'Aç',
    later: 'Uygulamanın kartından devam edin — sihirbaz nerede kaldığını gösterir.',
    resume: 'Kuruluma devam et',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} evde cevap verecek`,
    stepVoice: 'Bilgisayardaki ses',
    stepApp: (name: string) => `${name} başlatılıyor`,


    sayWord: (word: string) => `Şöyle deyin: “${word}, nasılsın?”`,
    sayPhrase: (word: string, phrase: string) => `Şöyle deyin: “${word}, ${phrase}”`,
    vpnPhrase: 'VPN’i aç',
    readyApp: (name: string) => `Bitti: ${name} çalışıyor`,
    settling: (name: string) => `${name} henüz ayarlanıyor`,
    settlingModel: (name: string, percent: number) => `${name} ayarlanıyor · model ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} ayarlanıyor · ses ${percent} %`,
    settlingStalled: (name: string) => `${name} ayarlanıyor · indirme durdu — yeniden deniyorum`,
    settlingAway: (name: string) => `${name} ayarlanıyor · bilgisayar bekleniyor`,
    settlingFailed: (name: string) => `${name}: ses kurulamadı`,
    settlingTitle: (name: string) => `${name} ayarlanıyor`,
    settlingAbout: 'Karakter ve kelimesi hazır. Ses bilgisayara kuruluyor — o zamana kadar eski ses cevap verir, yenisi kendiliğinden devreye girer.',
    settlingModelRow: 'Ses modeli',
    settlingModelWait: 'indirme hazırlanıyor',
    settlingModelDone: 'kuruldu',
    settlingAwayLong: 'bilgisayar çevrimdışı — geri gelince devam edecek',
    settlingVoiceRow: 'Karakterin sesi',
    settlingVoiceOn: 'devreye giriyor',
    settlingVoiceLater: 'modelden sonra',
    settlingDrop: 'Takibi bırak',
    settlingNothingToRetry: 'Yeniden denenecek bir şey yok: ses artık modeli beklemiyor.',
    pillWaits: (name: string) => `${name} — Hoparlör bekleniyor`,
    pillPreparing: (name: string) => `${name} — Hoparlörde hazırlanıyor`,
    pillBlocked: (name: string) => `${name}: Hoparlör setini indiremiyor`,
    blockedTitle: (name: string) => `${name} henüz kurulamıyor`,
    blockedText: (why: string) => `Hoparlör bu karakterle birlikte seti indiremiyor. Her iki dakikada bir yeniden deniyorum. Neden: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'akış cevap vermiyor',
    blockedDrop: 'Kurma',
    blockedKeep: 'Bekle',
    pillGoing: (name: string, percent: number) => `${name} kuruluyor, %${percent}`,
    pillMany: (count: number, percent: number) => `${count} ${plural(count, { one: 'uygulama', other: 'uygulama' })} kuruluyor, %${percent}`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Bitti: ${name}`,
    engineSection: 'Ses modeli',
    engineOnReady: (engine: string) => `${engine} üzerindeki ses — zaten kurulu`,
    engineOther: 'Başkasını seç',
    engineReady: 'bilgisayarda zaten kurulu',
    engineLoading: (percent: number) => `indiriliyor · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `${gb} GB indirilecek · RAM yaklaşık ${ram} GB`,
    engineWay: { snapshot: 'ses onun için hazır', reference: 'sesi bir örnekten alır', none: '' },
    engineNoRoom: (need: string, free: string) => `sığmıyor: ${need} GB gerekli, ${free} GB boş`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `Bilgisayarda ${free} GB boş yer var: ${names.join(' ve ')} sığmıyor. ${fit} ${size ? `sığıyor — ${size} GB` : 'zaten kurulu'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `Bilgisayarda ${free} GB boş yer var. En küçük model olan ${smallest}, ${need} GB istiyor. ${more} GB daha yer açın.`,
    ramShort: (need: string, free: string) => `RAM dar: ses yaklaşık ${need} GB istiyor, ${free} GB boş — takılabılır.`,
    turboAway: (computer: string) => `“${computer}” bilgisayarı çevrimdışı — ses, uyandığında kurulacak. Seçim korunur.`,
    stepModel: (engine: string, computer: string) => `“${computer}” üzerinde ${engine} modeli`,
    stepVoiceOn: (name: string, computer: string) => `“${computer}” üzerinde ${name} sesi`,
    doneTitle: 'Bitti',
    alice: 'Hoparlör',
};

export default tr;

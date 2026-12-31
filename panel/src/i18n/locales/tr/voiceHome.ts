// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const tr: PartialTranslation<typeof ru> = {
    pageVoice: 'Ses',
    pageVoiceSub: 'Kim konuşuyor, model, kendi sesiniz',
    pageHearing: 'Duyuş',
    pageHearingSub: 'Kim dinliyor, model, kelime',

    waitTitle: 'Ses bekliyor',
    waitPill: (name: string) => `${name} kararınızı bekliyor`,
    waitPillFailed: (name: string) => `${name}: ses başlatılamadı`,
    waitPillModel: (name: string, model: string) => `${name}: ${model} kuruluyor`,
    waitPillAnyModel: (name: string) => `${name}: ses modeli kuruluyor`,
    waitPillBackup: (name: string) => `${name}: yedek ses kuruluyor`,
    backupCant: (name: string) => `${name} sesi bu bilgisayarda çalışmaz.`,
    backupCant__mac: (name: string) => `${name} sesi bu Mac’te çalışmaz.`,
    backupInstall: (name: string, voice: string) => `Yedek ses ${voice} kuruluyor. Burada ${name} bununla konuşacak.`,
    backupChip: (name: string) => `${name} · yedek ses`,
    waitPillFile: (name: string) => `${name}: ses indiriliyor`,
    waitPillImprint: (name: string) => `${name}: ses alınıyor`,
    waitPillPercent: (line: string, percent: number) => `${line} · %${percent}`,
    waitDot: 'Bir ses kararınızı bekliyor',
    waitOn: (computer: string) => `“${computer}” üzerinde`,
    waitMeanwhile: 'Siz yanıt verene kadar önceki ses konuşur.',
    waitLater: 'Sonra karar ver',
    waitAdminOnly: 'Yalnızca evin sahibi yanıtlayabilir.',

    modelTitle: (name: string) => `“${name}” ses modeli`,
    modelSub: (computer: string) => `“${computer}” üzerinde seslenir`,
    modelNow: (engine: string, state: string) => `Şu an ${engine}, ${state}`,
    modelApply: (engine: string) => `${engine} üzerine geç`,
    modelApplied: 'Seçim kaydedildi: model bilgisayara kurulur, ses de kendi kendine geçer.',
    modelAway: 'Sesin olduğu bilgisayar çevrimdışı. Modeli geri geldiğinde seçebilirsiniz.',
    modelNone: 'Bilgisayarda bu sesin seslenebileceği bir model yok, bu yüzden yedek ses konuşuyor.',
    modelNoRoom: (list: string, free: string) => `Bunlar diske sığmıyor: ${list}. ${free} GB boş yer var.`,
    ownHereOnly: 'Kendi sesiniz Turbo bilgisayarında kaydedilir. DuoWave’i orada açın: “Ayarlar” → “Deevi”.',

    ownRowSub: 'Kaydınızdan bir ses',
    ownCount: (n: number) => `Alınan sesler: ${n}`,
    ownCreate: 'Kendi sesinizi oluşturun',

    computerVoices: 'Bilgisayar sesleri',
    computerHearing: 'Bilgisayar duyuşu',

    wordTitle: 'Uyandırma kelimesi',
    wordsTitle: 'Kelimeler',
    wordIs: (word: string) => `“${word}” kelimesine yanıt verir.`,
    wordDefault: (word: string) => `“${word}” kelimesine yanıt verir, kutudan çıktığı gibi.`,
    wordAbout: 'Kendi kelimesi bir karakterle birlikte gelir. Henüz kelime yok; bunları katalogda bulabilirsiniz.',
    wordAboutMany: 'Tek bir kelimeyi dinler: başka birini açın, önceki kapanır. Kapalı kelime Hoparlörün hafızasını işgal etmez.',
    wordAliceOnly: (word: string) => `Yalnızca “${word}”`,
    wordListening: 'Dinliyor',
    wordOff: 'Kapalı',
    wordTurnOn: 'Aç',
    wordTurnOff: 'Kapat',
    wordFind: 'Kelime bul',
    wordRemoveAll: 'Tüm kelimeleri kaldır',
    wordRemoveAllTitle: 'Tüm kelimeler kaldırılsın mı?',
    wordRemoveAllText: 'Kelimeler Hoparlörden silinir, hafıza ve depolama boşalır. Hoparlör kendi kelimesine yanıt verir. Kelimeleri katalogdan geri getirebilirsiniz.',
    wordOpen: 'Bir karakter seçin',

    briefTitle: 'Ses ve duyuş',
    briefVoice: 'Ses',
    briefHearing: 'Duyuş',
    briefVoiceAbout: 'Kim konuşuyor, model, kendi sesiniz',
    briefHearingAbout: 'Tanıma modeli',

    onbOwnTitle: 'Ya da kendi sesiniz',
    onbOwnAbout: 'Hoparlör sizin sesinizle yanıt verebilir: bir dakikalık metni sesli okuyun, ses bir dakikada hazır olur.',
    onbOwnCreate: 'Kendi sesinizi oluşturun',
    onbOwnOn: 'Hazır: Hoparlör sizin sesinizle konuşuyor.',
    onbOwnStationMissed: (problem: string) => `Ses hazır, ama hoparlör ona geçmedi: ${problem}. “Ayarlar” → “Deevi” bölümünde değiştirin.`,
};

export default tr;

// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Konuşun, metin imlecin olduğu yere yazılır.',
    meetings: 'Aramayı kaydeder ve neyin kararlaştırıldığını yazar.',
    touch: 'Siz söyledikçe ekranda tıklar ve yazar.',
    needsAccess: 'İzin gerekiyor',
    unfit: 'Bu bilgisayara uygun değil',
    unfit__mac: 'Bu Mac’e uygun değil',
    recordings: (n: number): string => (n > 0 ? `Kayıtlar: ${n}` : 'Henüz kayıt yok'),

    // What a feature hears with
    auto: 'Otomatik',
    thisComputer: 'Bu bilgisayarda',
    thisComputer__mac: 'Bu Mac’te',
    openPage: (page: string) => `“${page}” sayfasını aç`,

    // Dictation
    moreDictation: 'Dil, tanıma, mikrofon, sesler, metin girişi',
    hearing: 'Duyma',
    sound: 'Ses',
    input: 'Metin girişi',

    // Meeting notes
    moreMeetings: 'Bilgisayarın sesi, dil, mikrofon, not türü',
    moreMeetings__mac: 'Mac’in sesi, dil, mikrofon, not türü',
    recent: 'Son kayıtlar',
    all: (n: number) => `Tümü: ${n}`,
    fewer: 'Daha az göster',
    transcriptAndNotes: 'Döküm ve notlar',

    // ScreenWave
    moreTouch: 'Kim çağırabilir, telefonlar, uygulamalar için notlar',
    touchKey: 'Basın ve ne yapılacağını söyleyin.',
    change: 'Değiştir',
    choose: 'Seç',
    works: 'Nasıl çalışır',
    touchHearing: 'Duyma',
    touchHearingSub: 'Konuşmada sizi ne duyuyorsa komutları da o duyar.',
    touchVoice: 'Yanıtların sesi',
    touchVoiceSub: 'Deevi hangi sesle yanıt veriyorsa o.',
};

export default words;

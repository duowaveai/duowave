// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'parça', other: 'parça' });

const tr: PartialTranslation<typeof ru> = {
    reading: 'Toplantılar okunuyor',
    notHere: 'Toplantılar bu bilgisayardaki DuoWave uygulamasında kaydedilir.',

    recordSection: 'Kayıt',
    start: 'Kaydı başlat',
    startSub: 'Mikrofonunuz ve bilgisayarın sesi, yani aramadaki karşınızdakiler kaydedilir. Dekont sırayla gelir.',
    startSubMic: 'Mikrofonunuz kaydedilir. Dekont sırayla gelir.',
    stop: 'Durdur',
    recording: 'Kaydediliyor',
    microphone: (name: string) => `Mikrofon: ${name}`,
    fellBack: 'Seçilen mikrofon yok, otomatik olan dinliyor.',
    withSystem: 'Bilgisayarın sesi de kaydedilir.',
    withoutSystem: 'Bilgisayarın sesi kaydedilmez, yalnızca mikrofon.',
    finishing: (left: number) => (left > 0 ? `Dekont tamamlanıyor: ${left} ${pieces(left)} kaldı.` : 'Toplantı kaydediliyor.'),
    waitingWords: 'Kelimeler tanınır tanınmaz burada görünür.',
    missed: (n: number) => `${n} ${pieces(n)} tanınmadı. Sesleri kayıtta var.`,
    micStopped: (problem: string) => `Mikrofon dinlemeyi kesti: ${problem}`,
    systemStopped: (problem: string) => `Bilgisayarın sesi kaydedilmez oldu: ${problem}`,
    savingFailed: (problem: string) => `Kayıt diske yazılmıyor: ${problem}`,
    you: 'Siz',
    others: 'Karşınızdakiler',

    settingsSection: 'Nasıl kaydedilir',
    systemSound: 'Bilgisayarın sesi',
    systemSoundSub: 'Zoom, Meet, Telegram ve diğer aramalardaki karşınızdakilerin sesleri. Bu kapalıyken yalnızca mikrofonunuz kaydedilir.',
    systemSoundMac: 'Bir Mac, kendi sesini macOS 14.6’dan itibaren kaydeder. Bu Mac’te yalnızca mikrofon kaydedilir.',
    systemSoundLinux: 'Linux’ta bilgisayarın sesi henüz kaydedilmiyor. Yalnızca mikrofon kaydedilir.',
    systemSoundNo: 'Bu bilgisayar kendi sesini kaydedemiyor. Yalnızca mikrofon kaydedilir.',
    systemSoundAsk: 'İlk seferde macOS bilgisayarın sesini kaydetmek için izin ister.',
    languageTitle: 'Toplantı dili',
    languageSub: 'İnsanların konuştuğu dil. Notlar da bu dille yazılır.',
    hearingTitle: 'Tanıyan',
    hearingNote: 'Ses yalnızca bulut seçiliyse buluta gider.',
    micTitle: 'Mikrofon',

    notesSection: 'Notlar',
    templateTitle: 'Not türü',
    templateSub: 'Düşünme toplantıyı nasıl düzenler: ne konuşuldu, ne kararlaştırıldı, kim ne yapıyor.',
    templates: {
        standard_meeting: 'Standart toplantı',
        daily_standup: 'Günlük stand-up',
        project_sync: 'Proje eşitlemesi',
        retrospective: 'Retrospektif',
        client_call: 'Müşteri görüşmesi',
    },
    notesAtEnd: 'Notlar toplantıdan hemen sonra',
    notesAtEndSub: 'Aksi hâlde toplantıdaki “Not al” ile yapılır.',
    writer: (model: string) => `Notları Düşünme yazar: ${model}.`,
    writerAny: 'Notları Düşünme yazar.',
    writerCloud: 'Bu bir bulut modeli: notlar için dekont ona gider.',
    writerNone: 'Notları Düşünme yazar, ama o henüz ayarlanmadı.',
    openModel: '“Model”i aç',

    listSection: 'Kayıtlı toplantılar',
    listEmpty: 'Henüz toplantı yok. Arama başlayınca kaydı başlatın.',
    untitled: (when: string) => `Toplantı ${when}`,
    minutes: (n: number) => `${n} dk`,
    stateCut: 'Yarım kaldı',
    stateRecording: 'Kaydediliyor',
    notesChip: 'Notlar',
    writingChip: 'Notlar yazılıyor',
    kept: 'Ses, dekont ve notlar bu bilgisayarda, DuoWave’in veri klasöründe saklanır.',

    back: 'Toplantılar',
    notFound: 'Böyle bir toplantı yok.',
    cut: 'Kayıt yarım kaldı: uygulama bitmeden kapandı. Son kayıt noktasına kadar her şey korunur.',
    makeNotes: 'Not al',
    remakeNotes: 'Yeniden yap',
    writingNotes: 'Notlar yazılıyor…',
    noNotes: 'Henüz not yok.',
    notesFailed: (problem: string) => `Notlar oluşturulamadı: ${problem}`,
    copyNotes: 'Kopyala',
    copied: 'Kopyalandı',
    transcript: 'Dekont',
    transcriptEmpty: 'Toplantıda hiç kelime yoktu.',
    reveal: (mac: boolean) => (mac ? "Finder’da göster" : 'Klasörde göster'),
    remove: 'Toplantıyı sil',
    removeTitle: 'Toplantı silinsin mi?',
    removeText: 'Ses, dekont ve notlar bu bilgisayardan silinir. Geri getirilemezler.',
    removeYes: 'Sil',
};

export default tr;

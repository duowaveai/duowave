// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'adım', other: 'adım' });

const words: PartialTranslation<typeof ru> = {
    reading: 'Okunuyor…',
    notHere: "Ekran kontrolü, Apple silicon işlemcili bir Mac üzerindeki DuoWave uygulamasında çalışır.",

    // Model
    modelSection: 'Model',
    modelTitle: 'Dexter-1',
    phaseOff: 'Kapalı',
    phaseMissing: 'İndirilmedi',
    phaseInstalling: 'İndiriliyor',
    phaseReady: 'İndirildi, komut gelene kadar uyuyor',
    onDisk: (size: string) => `Diskte ${size}`,
    phaseStarting: 'Başlatılıyor',
    phaseRunning: 'Çalışıyor',
    sleepTitle: 'Model uyur',
    sleepSub: "Uyuyan model yaklaşık 4,2 GB belleği geri verir; uykudan sonraki ilk komut, modelin başlamasını bekler, en fazla bir dakika.",
    sleepNeverSub: 'Model hiç uyumaz ve yaklaşık 4,2 GB belleği tutar; buna karşılık komutlar hemen başlar.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `${minutes} dk komut gelmeyince` : `${minutes / 60} sa komut gelmeyince`),
    sleepNever: 'Hiçbir zaman',
    phaseFailed: 'Başlamadı',
    download: (size: string) => `İndir, ${size}`,
    phaseOutdated: 'Yeni sürüm çıktı',
    update: (size: string) => `Güncelle, ${size}`,
    updateNote: (size: string) => `Dexter'ın yeni sürümü çıktı. Model zaten diskte: yalnızca programları iner, ${size}.`,
    cancel: 'Vazgeç',
    retry: 'Yeniden dene',
    stepChecking: 'Bilgisayar denetleniyor',
    stepServer: "Dexter sunucusunun ortamı hazırlanıyor",
    stepClient: "Dexter istemcisinin ortamı hazırlanıyor",
    stepModel: (got: string, total: string) => `Model indiriliyor: ${total} içinden ${got}`,
    stepVerifying: 'Dosyalar denetleniyor',
    downloadNote: (size: string) =>
        `Yalnızca Dexter-1 ve onun ortamı iner, ${size}. Duyma, ses ve düşünme, DuoWave'de zaten seçili olanlardır. Model çalışırken yaklaşık 4,2 GB bellek kaplar; komut gelmeyince uykuya dalar, ne zaman uyuyacağı aşağıda seçilir.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB bellek`,
    machineChip: 'Mac',
    checkAgain: 'Yeniden denetle',
    notThisMac: 'Bu bilgisayarda yok: ekran kontrolü için Apple silicon işlemcili bir Mac gerekir.',
    lowMemory: 'Bellek az: en az 8 GB gerekir.',
    tightOn: 'Yine de aç',
    tightText: (memory: number) => `Bellek dar, ${memory} GB: ekran kontrolü başlayacak, ama diğer programlar bunu hissedecek.`,
    paused: 'Dexter sunucusu beş dakikada üç kez çöktü ve bekliyor.',
    remove: 'Modeli kaldır',
    removeAsk: 'Dexter-1 modeli kaldırılsın mı?',
    removeText: 'Model ve onun ortamı silinir. Geri gelmeleri yalnızca yeniden indirilmesiyle olur.',

    // Permissions
    permissionsSection: 'macOS izinleri',
    accessibility: 'Erişilebilirlik',
    accessibilitySub: 'Diğer programlarda tıklayın ve yazın.',
    screen: 'Ekran Kaydı',
    screenSub: 'Nereye tıklanacağını bilmek için ekranı görün.',
    allowed: 'İzin verildi',
    allow: 'İzin ver',
    permissionHint: "Sistem sormadıysa, açılan Sistem Ayarları'nda DuoWave'i açın. Ekran Kaydı yalnızca DuoWave yeniden başladıktan sonra çalışabilir.",

    // Shared with DuoWave
    sharedSection: 'DuoWave ile ortak',
    thinkingTitle: 'Ekran için düşünme',
    thinkingNone: 'Model seçilmedi: «Model» bölümünden birini seçin.',
    online: 'internet üzerinden',
    noPictures: 'Bu model resimleri görmez. Ekran kontrolü için gören bir model gerekir.',
    hearingVoice: 'Duyma ve yanıt sesi',
    hearingVoiceSub: '«Ses ve duyma» bölümündekiyle aynı.',
    open: 'Aç',

    // How to call it
    callSection: 'Nasıl çağrılır',
    keyTitle: 'Kendi tuşu',
    keySub: 'Basılı tutun ve konuşun: cümle hemen ekrana komut olur.',
    keyChange: 'Değiştir',
    keyTaken: 'Bu tuşu başka bir program kullanıyor: başka birini seçin.',
    keyUnreadable: 'Bu tuş olarak okunmuyor: başka birini seçin.',
    voiceTitle: 'Sesle',
    voiceSub: "«Bilgisayarda» diyerek başlayın: «Bilgisayarda Notlar'ı aç». Ya da «Sesle kontrol» düğmesine basın: «yeter» diyene kadar her cümle komut olur.",
    listen: 'Sesle kontrol',
    listeningTitle: 'Komutlar dinleniyor',
    listeningSub: 'Her cümle ekrana bir komuttur. Bitirmek için «yeter» deyin veya düğmeye basın.',
    listenStop: 'Yeter',
    listenOnTitle: 'Komuttan sonra dinlemeye devam et',
    listenOnSub: 'Sesli bir komuttan sonra mikrofon açık kalır. Ekran çalışırken onu düzeltebilir, «ne yapıyorsun?» diye sorabilir ya da «sonra …» diyebilirsiniz. Bitirmek için «yeter» deyin.',
    aloudTitle: 'Sesli yanıtla',
    aloudSub: 'Ekran yanıtlarını sesli söyler. Kapalıyken yanıtlar Ada’da görünür, iş bitince bir bildirim gelir.',
    commandTitle: 'Ya da yazın',
    commandPlaceholder: "Örneğin: Notlar'ı aç ve «Ekmek al» notunu oluştur",
    commandGo: 'Yap',
    commandTry: 'Basmadan dene',
    commandTryHint: 'Gerçek ekranda tek adım: modelin neye basacağı ekranda işaretlenir, hiçbir şeye basılmaz',

    // Safety
    safetySection: 'Güvenlik',
    mayTitle: 'Ekranda ne yapılabilir',
    maySub: 'Gönderme, satın alma veya silme: yalnızca siz onaylarsanız.',
    whoTitle: 'Sesle kim çağırabilir',
    whoValue: 'Yalnızca siz',
    whoStations: "Siz ve Evin hoparlörleri",
    whoSub: "Bu Mac'ten: kendi tuşu, düğme ve «Bilgisayarda …» sözleriyle. Hoparlörlerden değil.",
    whoStationsSub: "Bu Mac'ten ve Evin hoparlörlerinden: «Alice, bilgisayarda …».",
    whoStationsWarn: 'Sesler henüz birbirinden ayırt edilmiyor: hoparlörün yanındaki herkes ekrana komut verebilir.',
    phonesTitle: 'Telefonlar',
    phonesSub: "Evin telefonlarından, Ev'de ve dışarıdan ekrana sesli komutlar. Gönderme, satın alma veya silme yalnızca bu Mac'te.",

    // A work acts
    actingTitle: 'DuoWave ekranı kontrol ediyor',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} yapıldı` : line),
    actingStarted: 'Başlıyor',
    stop: 'Durdur',
    escapeHint: 'Escape veya kendi fareniz de durdurur.',

    // The rights sheet
    rightAct: 'Tıklama ve yazma',
    rightActSub: 'Aşağıda kendi kuralı olmayan uygulamalarda.',
    rightOpen: 'Uygulamaları açma',
    rightDangerous: 'Gönderme, satın alma, silme',
    rightDangerousSub: 'Yalnızca DuoWave penceresinde sizin «evet»inizle: asla sesle, asla hap içinde değil.',
    rightOnline: 'Ekranı internet üzerinden bir modele gösterme',
    rightOnlineSub: "Düşünme bu Mac'te değilken yapıldığında, ekran görüntüleri oraya gider.",
    passwords: 'Parolalar ve kart bilgileri',
    passwordsSub: 'Bunları yalnızca siz yazarsınız.',
    never: 'Hiçbir zaman',
    appsTitle: 'Uygulamalar',
    appsNone: '«… uygulamasında tıklama ve yazma?» sorusuna «Her zaman» yanıtını verdiğinizde burada bir kural belirir. Soru, «Tıklama ve yazma» «Sor» iken gelir.',
    appRemove: 'Kaldır',
    neverApps: 'DuoWave, Anahtar Zinciri ve Parolalar: asla, sayfada ne yazarsa yazsın.',
    limitsTitle: 'Sınırlar',
    steps: 'Bir komutun adımları',
    minutes: 'Bir komutun dakikaları',

    // The key
    keyWindow: 'Ekran kontrolünün tuşu',
    keyRecord: 'Kaydet',
    keyPress: 'Kombinasyona basın',
    keyCancel: 'Vazgeç',
    keyNeedsModifier: '⌃, ⌥ veya ⌘ içeren bir kombinasyon gerekir.',
    keyUnknown: 'Bu tuş alınamaz.',
    keyDefault: (label: string) => `Önceki gibi: ${label}`,
    keyHint: 'Konuşurken basılı tutun. Bıraktığınızda DuoWave başlar.',

    // The switch
    onTitle: "Bu Mac'te ekran kontrolü",
    onSub: "DuoWave sizin komutunuzla ekranda tıklar ve yazar. Dexter-1 modeli bu Mac'te çalışır.",
    experimental: 'Deneysel özellik',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Komutun adımları',
    notesTitle: 'Uygulama notları',
    notesSub: "DuoWave'in bir uygulamada çalışırken okuduğu ipuçları.",
    notesHint: 'Her satır bir nottur, uygulama başına en fazla beş tane. Notlar «Ekranda ne yapılabilir» sorularının yerine geçmez.',
    notesNoApps: 'DuoWave bir uygulamada çalışıp siz «Her zaman» dediğinizde uygulamalar burada belirir.',
    notesPlaceholder: 'Örneğin: yalnızca özel sohbetlerde yanıt ver',
    notesSave: 'Kaydet',
    notesCancel: 'Vazgeç',
    notesDelete: 'Notları sil',
    notesWith: 'Notlu',
    notesAdd: 'Uygulama ekle',
    notesPick: 'Bir uygulama seçin',
    // The layer over the screen: the question in place
};

export default words;

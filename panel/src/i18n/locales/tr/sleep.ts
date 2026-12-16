// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'sohbet', other: 'sohbet' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `El ile uyku · ${day}, ${time}`,
    nightAt: (day: string) => `${day} gecesi`,
    running: 'Sürüyor…',
    rolledBack: 'Geri alındı. Yaptığı her şey eski hâline döndü.',
    didNothing: 'Hiçbir şey yapmadı.',
    stateDone: 'bitti',
    stateNothing: 'iş yok',
    stateWaiting: 'bekliyor',
    stateFailed: 'hata',
    orderMerge: (said: string) => `Tekrar birleştirildi: ${said}`,
    orderClose: (said: string) => `Artık öyle değil: ${said}`,
    orderPast: (said: string) => `Geçmişe taşındı: ${said}`,
    orderDate: (said: string) => `«Yarın» yerine tarih: ${said}`,
    orderAlias: (summary: string) => `Başka bir ad: ${summary}`,
    orderImportance: (said: string) => `Önem yeniden hesaplandı: ${said}`,
    orderRewrite: (said: string) => `Yeniden yazıldı: ${said}`,
    quote: (text: string) => `«${text}»`,
    diary: (name: string, day: string) => `Günlük: ${name} · ${day}`,
    homeSummary: (day: string) => `Ev için günün özeti · ${day}`,

    offTitle: 'Değerlendirme kapalı',
    offAbout:
        'Açarsanız hafıza geceleri günün sohbetlerini düşünür: tekrarları birleştirir, eskimişi kapatır ve günün özetini yazar. Sabah burada bir rapor olur, her değişiklik geri alınabilir.',
    turnOn: 'Aç',
    nights: 'Geceler',
    sleeping: 'Uyuyor…',
    runNow: 'Uykuyu şimdi başlat',
    sleepAt: (time: string, owner: string) => `Uyku, açık bir bölümün işi varsa, ${owner} saatinde ${time} itibarıyla başlar.`,
    sleepingNow: 'Şu an uyuyor.',
    pendingList: (n: number) => `Değerlendirme bekleyen: ${conversations(n)}.`,
    pickModel: 'Hafıza modelini seçin',
    reading: 'Okunuyor…',
    noNights: 'Henüz gece yok. Sohbetsiz bir gece işsiz geçer.',
    unfinished: 'tamamlanmadı',

    nightTitle: 'Gece',
    rollbackTitle: 'Gece geri alınsın mı?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Bu gece yapılan her şey eski hâline döner, gece boyunca okunanları sonraki gece yeniden okur.'
            : parts.length === 1
              ? `Bu gece «${parts[0]}» uyku bölümünün yaptığı her şey eski hâline döner, okuduklarını sonraki gece yeniden okur.`
              : `Bu gece ${formatList(parts.map((part) => `«${part}»`))} uyku bölümlerinin yaptığı her şey eski hâline döner, okuduklarını sonraki gece yeniden okur.`,
    rollbackOk: 'Geri al',
    undone: 'geri alındı',
    undo: 'Geri al',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `${from} zamanından beri`,
    headManual: (day: string) => `El ile uyku, ${day}`,
    headNight: (day: string) => `${day} gecesi`,
    runningSpan: (span: string) => `Sürüyor ${span}`,
    attempts: (n: number) => `deneme: ${n}`,
    thought: (n: number) => `düşünüldü: ${conversations(n)}`,
    rollBackNight: 'Geceyi geri al',
    rolledBackAt: (time: string) =>
        `Gece ${time} zamanında geri alındı. Yaptığı her şey eski hâline döndü, okuduklarını sonraki gece yeniden okur.`,
    parts: 'Uyku bölümleri',
    partsRunning: 'Uyku bölümleri hâlâ çalışıyor…',
    partsSilent: 'Uyku bölümleri hiçbir şey söylemedi.',
    orderGroup: (n: number) => `Düzen · ${n}`,
    lessonsGroup: (n: number) => `İş dersleri · ${n}`,
    lessonsAbout: 'Bir ders ancak kabul edilirse klasördeki işlerde kullanılır. Reddedilen bir daha önerilmez.',
    lessonAccept: 'Kabul et',
    lessonReject: 'Reddet',
    lessonWaits: 'karar bekliyor',
    lessonAccepted: 'kabul edildi',
    lessonRejected: 'reddedildi',
    lessonClosed: 'artık öyle değil',
    lessonNoFolder: 'klasör artık yok',
    notesGroup: (n: number) => `Gün özetleri · ${n}`,
    summaryOrDiary: 'Özet veya günlük',
    nextStep: 'Sonuçlar, karakterlerin dersleri ve yarının planları değerlendirmenin sonraki adımında gelir.',

    cloudTitle: 'Bulutta düşünülsün mü?',
    cloudText: (title: string) => `Hafızanın düşündüğü sohbetler ${title} hizmetine gider. Evdeki model bunsuz da yapar.`,
    cloudOk: 'İzin ver',
    brainName: 'cevap modeli',
    nowThinking: (title: string, model: string, where: string) => `Şu an düşünen: ${title}, ${model}, ${where}`,
    whereCloud: 'bulutta. Düşündükleri oraya gider.',
    whereHome: 'evde. Dışarıya hiçbir şey gitmez.',
    noHomeModel: 'Evde model yok, bu yüzden hafıza bekliyor. Listeden bir bulut modeli seçin ya da eve bir model ekleyin.',
    noBrainModel: '«Model» sayfasında model seçilmemiş, bu yüzden hafıza bekliyor.',
    modelGone: 'Bu model artık «Model» sayfasında yok, bu yüzden hafıza bekliyor. Başka bir model seçin.',
    modelTitle: 'Hafıza modeli',
    modelAbout:
        'Hafıza için düşünür: gece değerlendirme, ardından sohbetlerin gözden geçirilmesi. Cevap modelinden ayrı seçilir, evde ya da bulutta.',
    addHomeModel: 'Ev modeli «Model» sayfasında eklenir: bu bilgisayarda Ollama veya LM Studio.',
    optionHome: 'Kendi, evde',
    optionHomeIs: (title: string, model: string) => `Kendi, evde: ${title}, ${model}`,
    optionBrain: 'Cevaplarla aynı',
    optionBrainIs: (title: string, model: string) => `Cevaplarla aynı: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Evde',
    groupCloud: 'Bulutta',
    notInBrain: (model: string) => `${model}: «Model» sayfasında yok`,

    settingsTitle: 'Uyku ve değerlendirme',
    waitingHere: 'Hafıza modelini bekliyor. Model yukarıda, «Nasıl hatırlar» bölümünde seçilir.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Hafıza modeli ${title}, ${model}, ${cloud ? 'bulutta' : 'evde'} düşünüyor.`,
    sleepLabel: 'Uyku',
    sleepAbout: (owner: string, zone: string | null) =>
        `Gece, ${owner} saatine göre sakin bir saatte${zone ? ` (${zone})` : ''}, açık bir bölümün işi varsa.`,
    sleepTimeLabel: 'Uyku saati',
    runNowTitle: 'Şimdi uyusun',
    runNowAbout: `Geceyi beklemeden uykuyu başlatın.`,
    runShort: 'Başlat',
    reflection: 'Değerlendirme',
    reflectionDefault: 'Varsayılan olarak kapalı.',
    reflectionAbout:
        'Gece günün sohbetlerini düşünür. Sabah rapor «Gecede» olur, her değişiklik geri alınabilir,整个 gece geri alınabilir.',
    partOrder: 'Düzen',
    partOrderAbout:
        'Tekrarları birleştirir, eskimişi kapatır, diğer adları bağlar, «yarın»ı tarihe çevirir, geçmişi geçmişe taşır ve önemi yeniden hesaplar.',
    partDay: 'Gün özeti',
    partDayAbout: 'Ev için kısa bir özet ve konuşan karakterin günlüğüne, onun sesinden bir yazı yazar.',
    workLessons: 'İş dersleri',
    workLessonsDefault: 'Varsayılan olarak kapalı.',
    workLessonsAbout:
        'Gece gün boyunca iş klasörlerinde olanları okur ve dersler önerir: burada testler nasıl çalıştırılır, tuzak nerededir, insan ne düzeltmiştir. Sabah bunlar «Gecede» kabul ya da reddedilir.',
    senseLessons: 'Sense öğreniyor',
    senseLessonsDefault: 'Varsayılan olarak kapalı.',
    senseLessonsAbout:
        'Gece olay günlüğünde Sense’i ve sohbet penceresini nerede düzelttiğinizi arar; örnekler ve eşik değişiklikleri önerir. Bunlar Ayarlar → Sense bölümünde kabul edilir.',
    senseGroup: (n: number) => `Sense öğreniyor · ${n}`,
    senseAbout: 'Buldukları ancak Ayarlar → Sense bölümünde kabul edilirse kullanılır (veya orada «Kendiliğinden uygula» açıksa).',
    senseStates: {
        proposed: 'karar bekliyor',
        applied: 'kullanımda',
        rejected: 'reddedildi',
        removed: 'kaldırıldı',
        reset: 'eski hâline döndürüldü',
        rolled_back: 'geri alındı',
        gone: 'artık saklanmıyor',
    },
    senseWindow: 'pencere',
    nextStepShort: 'Sonuçlar, karakterlerin dersleri ve yarının planları sonraki adımda gelir.',
};

export default words;

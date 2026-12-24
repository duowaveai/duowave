// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const tr: PartialTranslation<typeof ru> = {
    attention: 'Bir bakmaya değer',
    hearing: 'Dinleme',
    whereHere: 'burada',
    whereHelper: 'Yardımcı',
    whereCloud: 'bulut',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Ses',
    and: 've',
    // The state on the right
    works: 'çalışıyor',
    broken: 'çalışmıyor',
    notChosen: 'seçilmedi',
    limit: 'limit',
    look: 'bir bakılması lazım',
    preparing: (percent: number | null) => (percent === null ? 'hazırlanıyor' : `hazırlanıyor, %${percent}`),
    off: 'kapalı',
    starting: 'başlatılıyor',
    downloading: (percent: number | null) => (percent === null ? 'indiriliyor' : `indiriliyor, %${percent}`),
    stopping: 'durduruluyor',
    failed: 'hata',
    paused: '«Yeniden dene» bekliyor',
    notHere: 'bu bilgisayarda değil',
    // Hearing
    hearHere: 'Konuşmayı bu bilgisayarda tanıyor',
    hearHereStation: 'Konuşmayı Hoparlörün kendisi tanıyor',
    hearBy: (name: string) => `Konuşmayı «${name}» tanıyor`,
    hearCloud: (name: string) => (name ? `Konuşma bulutta tanınıyor, ${name}` : 'Konuşma bulutta tanınıyor'),
    hearYandex: 'Konuşmayı Hoparlörün bulutu tanıyor',
    hearNone: 'Şu anda konuşmayı kimse tanımıyor',
    // Model
    whereHearing: 'Konuşmanın tanındığı yer',
    whereVoice: 'Sesin duyulduğu yer',
    whereModel: 'Modelin düşündüğü yer',
    whereAbout: 'Seçilen cihaz bağlantıda olduğu sürece çalışır. Bağlantıda olmadığında Ev sıradaki cihazı alır.',
    whereHome: 'Evin karar verdiği gibi',
    whereHomeSub: '«Cihazlar» içindeki Turboların sırasına göre',
    whereNow: 'Şu anda çalışıyor',
    whereAway: 'Bağlantıda değil',
    modelAuto: (provider: string) => `${provider}, hızlı ve akıllı modeli DuoWave kendisi seçiyor`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, hızlı ${fast}, akıllı ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Hızlı ${fastProvider} içinde, akıllı ${smartProvider} içinde`,
    modelEnv: (title: string, model: string) => `Başlatma ayarlarından: ${title}, ${model}`,
    modelNone: 'Henüz model seçilmedi',
    // Voice
    speakHere: 'Bu bilgisayarda sesli yanıtlıyor',
    speakHereStation: 'Hoparlörün kendisi sesli yanıtlıyor',
    speakBy: (name: string) => `«${name}» sesli yanıtlıyor`,
    speakCloud: (name: string) => (name ? `Ses buluttan geliyor, ${name}` : 'Ses buluttan geliyor'),
    speakAlice: 'Hoparlörün sesiyle yanıtlıyor',
    speakNone: 'Şu anda sesli kimse yanıtlamıyor',
    // Agent
    agentBox: 'Bu bilgisayardaki kendi Linux makinesinde',
    agentElsewhere: 'Bu bilgisayar için henüz yerleşik ajan yok. Kendi Ajanınızı «Ajan» sayfasında bağlayabilirsiniz.',
    // Connections
    connectedNone: 'Henüz hiçbir şey bağlı değil',
    connectedMore: (names: string, more: number) => `${names} ve ${more} tane daha`,
    connectedCount: (n: number) => `${n} bağlı`,
    connectedZero: 'yok',
    // Devices
    count: (n: number) => (['bir', 'iki', 'üç', 'dört'][n - 1] ?? String(n)),
    hears: 'duyuyor',
    thinks: 'düşünüyor',
    speaks: 'konuşuyor',
    thisComputer: 'Bu bilgisayar',
    offline: (n: number) => `bağlantıda değil: ${n}`,
    // This computer
    launchAtLogin: 'Girişte başlat',
    launchAtLoginSub: 'DuoWave bilgisayarla birlikte başlar ve arka planda çalışır.',
    keepAwake: 'Bilgisayarın uyumamasını sağla',
    keepAwakeSub: 'Ajan siz yokken işleri bitirir. Ekran kararabilir.',
};

export default tr;

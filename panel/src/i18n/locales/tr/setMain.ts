// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const tr: PartialTranslation<typeof ru> = {
    attention: 'Bir bakmaya değer',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'çalışmıyor',
    notChosen: 'seçilmedi',
    limit: 'limit',
    look: 'bir bakılması lazım',
    preparing: (percent: number | null) => (percent === null ? 'hazırlanıyor' : `hazırlanıyor, %${percent}`),
    // Hearing
    // Model
    whereHearing: 'Konuşmanın tanındığı yer',
    whereVoice: 'Sesin duyulduğu yer',
    whereModel: 'Modelin düşündüğü yer',
    whereAbout: 'Seçilen cihaz bağlantıda olduğu sürece çalışır. Bağlantıda olmadığında Ev sıradaki cihazı alır.',
    whereHome: 'Evin karar verdiği gibi',
    whereHomeSub: '«Cihazlar» içindeki Turboların sırasına göre',
    whereNow: 'Şu anda çalışıyor',
    whereAway: 'Bağlantıda değil',
    // Voice
    // Agent
    // Connections
    nobody: 'Hiç kimse',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'Modelleri DuoWave seçiyor',
    modelPair: (fast: string, smart: string) => `Hızlı: ${fast}, akıllı: ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Henüz hiçbir şey bağlı değil',
    connectedMore: (names: string, more: number) => `${names} ve ${more} tane daha`,
    // Devices
    // This computer
    launchAtLogin: 'Girişte başlat',
    launchAtLoginSub: 'DuoWave bilgisayarla birlikte başlar ve arka planda çalışır.',
    launchAtLoginSub__mac: 'DuoWave Mac’le birlikte başlar ve arka planda çalışır.',
    keepAwake: 'Bilgisayarın uyumamasını sağla',
    keepAwake__mac: 'Mac’in uyumamasını sağla',
    keepAwakeSub: 'Ajan siz yokken işleri bitirir. Ekran kararabilir.',
};

export default tr;

// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'Evde bir gün, sessiz saatleriyle birlikte',
    night: 'Sessiz',
    day: 'DuoWave ilk konuşan olabilir',
    dayAll: 'Sessiz saat yok',
    fromChip: 'Başlangıç',
    toChip: 'Bitiş',
    fromLabel: 'Sessiz saatlerin başlangıcı',
    toLabel: 'Sessiz saatlerin bitişi',
    now: (time: string) => `Şu an ${time}`,
    dnd: 'Rahatsız etmeyin',
    dndOn: (at: string) => `${at} saatine kadar sessizlik: DuoWave, ajanlar ve uygulamalar yalnızca yanıt verir. Haberler bekler.`,
    dndOff: 'Hemen şimdi sessizlik gerektiğinde açın. 12 saat sonra kendiliğinden kapanır.',
    quiet: 'Sessiz saatler',
    quietAbout: 'Bu saatlerde DuoWave, ajanlar ve uygulamalar kendiliğinden konuşmaz, yalnızca yanıt verir. Haberler sabahı bekler.',
    quietOff: 'Kapalı: DuoWave, ajanlar ve uygulamalar her an konuşabilir.',
    when: 'Ne zaman sessiz',
    until: '–',
    zone: 'Saat dilimi',
    zoneAbout: 'Sessiz saatler, programlar, gece işleri ve yanıtlardaki saat buna göre işler.',
    zoneOwn: 'Bu bilgisayardaki gibi',
    zoneOwn__mac: 'Bu Mac’teki gibi',
    zoneOwnStation: 'Hoparlördeki gibi',
    zoneNone: 'Seçilmedi',
    zoneNoneAbout: 'Bu bilgisayar saat dilimini bildirmedi. Evin olduğu şehri veya ülkeyi seçin.',
    zoneNoneAbout__mac: 'Bu Mac saat dilimini bildirmedi. Evin olduğu şehri veya ülkeyi seçin.',
    zonePick: 'Saat dilimi seçin',
    zoneSearch: 'Şehir veya ülke',
    zoneNotFound: 'Hiçbir şey bulunamadı. Bir ülke veya daha büyük bir şehir deneyin.',
    zoneMore: (n: number) => `İlk ${n} sonuç gösteriliyor. Aramayı daraltın.`,
    nightWork: 'Gece işleri',
    nightAbout: 'Deevi siz uyurken hafızasını ve derslerini düzenler.',
    schedule: 'Program',
    toTime: 'Sessiz saatler ve program',
    toTimeSub: 'Ajanın sustuğu saatler, takipleri, hatırlatıcıları ve saate bağlı görevleri',
};

export default words;

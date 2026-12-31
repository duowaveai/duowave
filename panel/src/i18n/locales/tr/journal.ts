// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const tr: PartialTranslation<typeof ru> = {
    keepNone: 'Saklama',
    keepWeek: 'Bir hafta',
    keepMonth: 'Bir ay',
    keepYear: 'Bir yıl',
    keepDays: (days: number) => `${days} g`,
    noSessions: 'Hub oturumları vermedi. Daha sonra tekrar deneyin.',

    stationTitle: 'Hoparlör',
    disconnected: (ago: string) => `bağlantısı koptu ${ago}`,
    connected: (ago: string) => `bağlandı ${ago}`,
    firmware: 'donanım yazılımı',
    events: 'olay',
    canSpeak: 'konuşabiliyor',
    yandexOn: 'Hoparlörün bulutu bağlı',
    yandexOff: 'Hoparlörün bulutu yok',

    noWords: 'Kelime yok',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` şu an: ${time}`,
    noSteps: 'Adım yok: istek başlamadan bitti.',

    keepLabel: 'Günlüğü sakla',
    keepAria: 'İstek günlüğü ne kadar saklansın',
    deleteAllNow: 'İstek günlüğünün tamamı şimdi silinecek.',
    deleteOlderNow: (days: number) => `${days} günden eski istekler şimdi silinecek.`,
    delete: 'Sil',

    requests: 'İstekler',
    notKept: 'saklanmıyor',
    keptFor: (days: number) => `${days} g saklanıyor`,
    emptyStation: 'Henüz bir şey yok. Hoparlöre sorun; yanıtlarken istek burada görünür.',
    emptyComputer: 'Henüz bir şey yok. “Söyle”e basıp sorun; DuoWave yanıtlarken istek burada görünür.',
    loading: 'Yükleniyor…',
    more: 'Daha fazla',
    noRightStation: 'Hoparlöre söylenenleri, evin sahibinin günlük hakkı verdiği herkes görebilir.',
    noRightComputer: 'DuoWave’e söylenenleri, evin sahibinin günlük hakkı verdiği herkes görebilir.',

    unsupported: 'Henüz desteklenmiyor',
    unsupportedEmpty: 'Boş: istenen her şey bir başkası tarafından karşılandı.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `“${name ?? '…'}” kelimesiyle` : activator === 'button' ? 'düğmeyle' : activator === 'answer' ? 'bir soruya yanıt olarak' : 'yazılarak',
    firstWord: (time: string) => `ilk kelime ${time} içinde`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `token ${input} → ${output}${cached ? `, ${cached} önbellekten` : ''}${rounds > 1 ? `, ${rounds} tur` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Düşünme',
    thinkingCard: (tokens: string, n: number) => `kart ${tokens} ${plural(n, { one: 'token', other: 'token' })}`,
    thinkingFast: (step: string) => `hızlı yol: ${step}`,
    thinkingOpened: (groups: string) => `açılan: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'tur', other: 'tur' })}`,
    thinkingFirstWord: (time: string) => `ilk kelime ${time}`,
    thinkingShadow: {
        hit: 'gölgedeki kart: yeterdi',
        miss: 'gölgedeki kart: yetmezdi',
        none: 'gölgedeki kart: araç gerekmedi',
    },
    thinkingWaits: (n: number) => `beklemeler: ${n}`,
    thinkingNext: {
        cut: 'sözü kesildi',
        repeated: 'tekrarladı',
        not_that: 'o değil',
        answered: 'soruyu yanıtladı',
    },
    thinkingGroups: {
        weather: 'hava durumu',
        news: 'haberler',
        calendar: 'takvim',
        timers: 'zamanlayıcılar',
        alarms: 'alarmlar',
        memory: 'hafıza',
        works: 'işler',
        music: 'müzik',
        radio: 'radyo',
        sound: 'ses',
    },
};

export default tr;

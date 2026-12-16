// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const tl: PartialTranslation<typeof ru> = {
    keepNone: 'Huwag itago',
    keepWeek: 'Isang linggo',
    keepMonth: 'Isang buwan',
    keepYear: 'Isang taon',
    keepDays: (days: number) => `${days} araw`,
    noSessions: 'Hindi nagbalik ng sessions ang Hub. Subukan ulit mamaya.',

    stationTitle: 'Speaker',
    disconnected: (ago: string) => `nakadiskonekta ${ago}`,
    connected: (ago: string) => `nakakonekta ${ago}`,
    firmware: 'firmware',
    events: 'mga event',
    canSpeak: 'marunong magsalita',
    yandexOn: 'Nakakonekta ang cloud ng Speaker',
    yandexOff: 'Walang cloud ang Speaker',

    noWords: 'Walang salita',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` nang ${time}`,
    noSteps: 'Walang steps: natapos ang request bago pa ito magsimula.',

    keepLabel: 'Itago ang journal',
    keepAria: 'Gaano katagal itatago ang journal ng mga request',
    deleteAllNow: 'Buburahin na ngayon ang buong journal ng mga request.',
    deleteOlderNow: (days: number) => `Buburahin na ngayon ang mga request na mas luma sa ${days} araw.`,
    delete: 'Burahin',

    requests: 'Mga Request',
    notKept: 'hindi itinatago',
    keptFor: (days: number) => `itatago nang ${days} araw`,
    emptyStation: 'Wala pa. Tanungin ang Speaker, at lalabas dito ang request habang sumasagot ito.',
    emptyComputer: 'Wala pa. Pindutin ang “Sabihin” at magtanong, at lalabas dito ang request habang sumasagot si DuoWave.',
    loading: 'Naglo-load…',
    more: 'Pa',

    noRightStation: 'Nakikita ng sinumang binigyan ng administrator ng karapatan sa journal ang sinabi sa Speaker.',
    noRightComputer: 'Nakikita ng sinumang binigyan ng administrator ng karapatan sa journal ang sinabi kay DuoWave.',
    unsupported: 'Hindi pa suportado',
    unsupportedEmpty: 'Walang laman: lahat ng hiniling ay naasikaso na ng iba.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `sa salita na “${name ?? '…'}”` : activator === 'button' ? 'sa button' : activator === 'answer' ? 'sagot sa tanong' : 'in-type',
    firstWord: (time: string) => `unang salita sa loob ng ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `tokens ${input} → ${output}${cached ? `, ${cached} mula sa cache` : ''}${rounds > 1 ? `, ${rounds} rounds` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Nag-iisip',
    thinkingCard: (tokens: string, n: number) => `card ${tokens} ${plural(n, { one: 'token', other: 'na token' })}`,
    thinkingFast: (step: string) => `mabilis na daan: ${step}`,
    thinkingOpened: (groups: string) => `binuksan: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'round', other: 'na round' })}`,
    thinkingFirstWord: (time: string) => `unang salita ${time}`,
    thinkingShadow: {
        hit: 'card sa shadow: sapat na sana',
        miss: 'card sa shadow: hindi sana sapat',
        none: 'card sa shadow: walang tools na kailangan',
    },
    thinkingWaits: (n: number) => `naghintay: ${n}`,
    thinkingNext: {
        cut: 'ini-cut',
        repeated: 'inulit',
        not_that: 'hindi iyon',
        answered: 'sumagot sa tanong',
    },
    thinkingGroups: {
        weather: 'panahon',
        news: 'balita',
        calendar: 'calendar',
        timers: 'mga timer',
        alarms: 'mga alarm',
        memory: 'alaala',
        works: 'mga trabaho',
        music: 'musika',
        radio: 'radyo',
        sound: 'tunog',
    },
};

export default tl;

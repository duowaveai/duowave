// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const bn: PartialTranslation<typeof ru> = {
    keepNone: 'রাখবেন না',
    keepWeek: 'এক সপ্তাহ',
    keepMonth: 'এক মাস',
    keepYear: 'এক বছর',
    keepDays: (days: number) => `${days} দিন`,
    noSessions: 'হাব সেশন দিতে পারেনি। পরে আবার চেষ্টা করুন।',

    stationTitle: 'স্পিকার',
    disconnected: (ago: string) => `${ago} আগে সংযোগ বিচ্ছিন্ন হয়েছে`,
    connected: (ago: string) => `${ago} আগে সংযুক্ত হয়েছে`,
    firmware: 'ফার্মওয়্যার',
    events: 'ইভেন্ট',
    canSpeak: 'কথা বলতে পারে',
    yandexOn: 'স্পিকারের ক্লাউড সংযুক্ত',
    yandexOff: 'স্পিকারের ক্লাউড নেই',

    noWords: 'কোনো কথা নেই',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` ${time}-এ`,
    noSteps: 'কোনো ধাপ নেই: শুরু হওয়ার আগেই অনুরোধ শেষ হয়ে গেছে।',

    keepLabel: 'জার্নাল রাখুন',
    keepAria: 'অনুরোধের জার্নাল কত দিন রাখা হবে',
    deleteAllNow: 'পুরো অনুরোধের জার্নাল এখন মুছে যাবে।',
    deleteOlderNow: (days: number) => `${days} দিনের পুরোনো অনুরোধগুলো এখন মুছে যাবে।`,
    delete: 'মুছুন',

    requests: 'অনুরোধ',
    notKept: 'রাখা হয় না',
    keptFor: (days: number) => `${days} দিন রাখা হয়`,
    emptyStation: 'এখনো কিছু নেই। স্পিকারকে কিছু জিজ্ঞেস করুন, উত্তর দেওয়ার সময় অনুরোধটি এখানে দেখা যাবে।',
    emptyComputer: 'এখনো কিছু নেই। “বলুন” চাপুন আর জিজ্ঞেস করুন, DuoWave উত্তর দেওয়ার সময় অনুরোধটি এখানে দেখা যাবে।',
    loading: 'লোড হচ্ছে…',
    more: 'আরও',

    noRightStation: 'স্পিকারকে যা বলা হয়েছে, তা শুধু তিনিই দেখতে পাবেন যাকে অ্যাডমিন জার্নালের অনুমতি দিয়েছেন।',
    noRightComputer: 'DuoWave-কে যা বলা হয়েছে, তা শুধু তিনিই দেখতে পাবেন যাকে অ্যাডমিন জার্নালের অনুমতি দিয়েছেন।',
    unsupported: 'এখনো সমর্থিত নয়',
    unsupportedEmpty: 'খালি: যা চাওয়া হয়েছে, সব কেউ না কেউ সামলেছে।',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `“${name ?? '…'}” শব্দ দিয়ে` : activator === 'button' ? 'বোতাম দিয়ে' : activator === 'answer' ? 'একটি প্রশ্নের উত্তর' : 'টাইপ করা',
    firstWord: (time: string) => `${time}-এ প্রথম শব্দ`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `টোকেন ${input} → ${output}${cached ? `, ক্যাশ থেকে ${cached}` : ''}${rounds > 1 ? `, ${rounds} রাউন্ড` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'চিন্তা',
    thinkingCard: (tokens: string, n: number) => `কার্ড ${tokens} ${plural(n, { one: 'টোকেন', other: 'টোকেন' })}`,
    thinkingFast: (step: string) => `দ্রুত পথ: ${step}`,
    thinkingOpened: (groups: string) => `খোলা হয়েছে: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'রাউন্ড', other: 'রাউন্ড' })}`,
    thinkingFirstWord: (time: string) => `প্রথম শব্দ ${time}`,
    thinkingShadow: {
        hit: 'ছায়ার কার্ড: যথেষ্ট হতো',
        miss: 'ছায়ার কার্ড: যথেষ্ট হতো না',
        none: 'ছায়ার কার্ড: কোনো টুল লাগবে না',
    },
    thinkingWaits: (n: number) => `অপেক্ষা: ${n}`,
    thinkingNext: {
        cut: 'মাঝপথে থামিয়ে দিয়েছে',
        repeated: 'আবার বলেছে',
        not_that: 'ওটা নয়',
        answered: 'প্রশ্নের উত্তর দিয়েছে',
    },
    thinkingGroups: {
        weather: 'আবহাওয়া',
        news: 'খবর',
        calendar: 'ক্যালেন্ডার',
        timers: 'টাইমার',
        alarms: 'অ্যালার্ম',
        memory: 'স্মৃতি',
        works: 'কাজ',
        music: 'সঙ্গীত',
        radio: 'রেডিও',
        sound: 'শব্দ',
    },
};

export default bn;

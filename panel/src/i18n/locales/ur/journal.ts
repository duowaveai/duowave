// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const ur: PartialTranslation<typeof ru> = {
    keepNone: 'نہ رکھیں',
    keepWeek: 'ایک ہفتہ',
    keepMonth: 'ایک مہینہ',
    keepYear: 'ایک سال',
    keepDays: (days: number) => `${days} دن`,
    noSessions: 'ہب نے سیشن نہیں دیے۔ بعد میں دوبارہ کوشش کریں۔',

    stationTitle: 'اسپیکر',
    disconnected: (ago: string) => `${ago} منقطع ہوا`,
    connected: (ago: string) => `${ago} منسلک ہوا`,
    firmware: 'فرم ویئر',
    events: 'واقعات',
    canSpeak: 'بول سکتا ہے',
    yandexOn: 'اسپیکر کا کلاؤڈ منسلک ہے',
    yandexOff: 'اسپیکر کا کلاؤڈ نہیں',

    noWords: 'کوئی لفظ نہیں',
    quote: (text: string) => `”${text}“`,
    quotePartial: (text: string) => `”${text}…“`,
    playAt: (time: string) => ` پر ${time}`,
    noSteps: 'کوئی مرحلہ نہیں: درخواست شروع ہوئے بغیر ختم ہو گئی۔',

    keepLabel: 'جرنل رکھیں',
    keepAria: 'درخواستوں کا جرنل کتنی دیر رکھنا ہے',
    deleteAllNow: 'درخواستوں کا پورا جرنل ابھی حذف ہو جائے گا۔',
    deleteOlderNow: (days: number) => `${days} دن سے پرانی درخواستیں ابھی حذف ہو جائیں گی۔`,
    delete: 'حذف کریں',

    requests: 'درخواستیں',
    notKept: 'نہیں رکھی جاتیں',
    keptFor: (days: number) => `${days} دن رکھی جاتی ہیں`,
    emptyStation: 'ابھی کچھ نہیں۔ اسپیکر سے پوچھیں، جواب دیتے وقت درخواست یہاں نظر آئے گی۔',
    emptyComputer: 'ابھی کچھ نہیں۔ ”بولیں“ دبائیں اور پوچھیں، جواب دیتے وقت درخواست یہاں نظر آئے گی۔',
    loading: 'لوڈ ہو رہا ہے…',
    more: 'مزید',

    noRightStation: 'اسپیکر سے جو کہا گیا وہ صرف وہ دیکھ سکتا ہے جسے ایڈمن نے جرنل کا حق دیا ہو۔',
    noRightComputer: 'DuoWave سے جو کہا گیا وہ صرف وہ دیکھ سکتا ہے جسے ایڈمن نے جرنل کا حق دیا ہو۔',
    unsupported: 'ابھی دستیاب نہیں',
    unsupportedEmpty: 'خالی: جو کچھ مانگا گیا وہ کسی نے نمٹا لیا۔',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `لفظ ”${name ?? '…'}“ سے` : activator === 'button' ? 'بٹن سے' : activator === 'answer' ? 'سوال کا جواب' : 'لکھ کر',
    firstWord: (time: string) => `پہلا لفظ ${time} میں`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `ٹوکن ${input} → ${output}${cached ? `، ${cached} کیش سے` : ''}${rounds > 1 ? `، ${rounds} چکر` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'سوچ',
    thinkingCard: (tokens: string, n: number) => `کارڈ ${tokens} ${plural(n, { one: 'ٹوکن', other: 'ٹوکن' })}`,
    thinkingFast: (step: string) => `تیز راستہ: ${step}`,
    thinkingOpened: (groups: string) => `کھلا: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'چکر', other: 'چکر' })}`,
    thinkingFirstWord: (time: string) => `پہلا لفظ ${time}`,
    thinkingShadow: {
        hit: 'سائے میں کارڈ: کافی ہوتا',
        miss: 'سائے میں کارڈ: کافی نہ ہوتا',
        none: 'سائے میں کارڈ: اوزاروں کی ضرورت نہیں',
    },
    thinkingWaits: (n: number) => `انتظار: ${n}`,
    thinkingNext: {
        cut: 'ٹوک دیا',
        repeated: 'دہرایا',
        not_that: 'وہ نہیں',
        answered: 'سوال کا جواب دیا',
    },
    thinkingGroups: {
        weather: 'موسم',
        news: 'خبریں',
        calendar: 'کیلنڈر',
        timers: 'ٹائمر',
        alarms: 'الارم',
        memory: 'حافظہ',
        works: 'کام',
        music: 'موسیقی',
        radio: 'ریڈیو',
        sound: 'آواز',
    },
};

export default ur;

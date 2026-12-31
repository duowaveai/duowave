// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const bn: PartialTranslation<typeof ru> = {
    attention: 'একবার দেখুন',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'কাজ করছে না',
    notChosen: 'বাছাই করা হয়নি',
    limit: 'সীমা',
    look: 'দেখার দরকার',
    preparing: (percent: number | null) => (percent === null ? 'প্রস্তুত হচ্ছে' : `প্রস্তুত হচ্ছে, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'কোথায় কথা চেনা হয়',
    whereVoice: 'কোথায় ভয়েস শোনা যায়',
    whereModel: 'কোথায় মডেল ভাবে',
    whereAbout: 'বাছাই করা ডিভাইস সংযুক্ত থাকা পর্যন্ত কাজ করে। সংযোগ না থাকলে বাড়ি পরেরটা নেয়।',
    whereHome: 'বাড়ি যেমন ঠিক করে',
    whereHomeSub: '“ডিভাইস”-এ Turbo-র ক্রম অনুযায়ী',
    whereNow: 'এখন কাজ করছে',
    whereAway: 'সংযুক্ত নয়',
    // Voice
    // Agent
    // Connections
    nobody: 'কেউ না',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'মডেল বেছে নেয় DuoWave',
    modelPair: (fast: string, smart: string) => `দ্রুত ${fast}, স্মার্ট ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'এখনও কিছু সংযুক্ত নয়',
    connectedMore: (names: string, more: number) => `${names} ও আরো ${more}`,
    // Devices
    // This computer
    launchAtLogin: 'সাইন ইন করার সময় চালু হবে',
    launchAtLoginSub: 'DuoWave কম্পিউটারের সাথে চালু হয় ও ব্যাকগ্রাউন্ডে কাজ করে।',
    launchAtLoginSub__mac: 'DuoWave Mac-এর সাথে চালু হয় ও ব্যাকগ্রাউন্ডে কাজ করে।',
    keepAwake: 'কম্পিউটার ঘুমাতে দেবেন না',
    keepAwake__mac: 'Mac ঘুমাতে দেবেন না',
    keepAwakeSub: 'আপনি না থাকলেও এজেন্ট কাজ শেষ করে। স্ক্রিন অন্ধকার হতে পারে।',
};

export default bn;

// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const bn: PartialTranslation<typeof ru> = {
    attention: 'একবার দেখুন',
    hearing: 'শোনা',
    whereHere: 'এখানে',
    whereHelper: 'সহায়ক',
    whereCloud: 'ক্লাউড',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'ভয়েস',
    and: 'ও',
    // The state on the right
    works: 'কাজ করছে',
    broken: 'কাজ করছে না',
    notChosen: 'বাছাই করা হয়নি',
    limit: 'সীমা',
    look: 'দেখার দরকার',
    preparing: (percent: number | null) => (percent === null ? 'প্রস্তুত হচ্ছে' : `প্রস্তুত হচ্ছে, ${percent}%`),
    off: 'বন্ধ',
    starting: 'চালু হচ্ছে',
    downloading: (percent: number | null) => (percent === null ? 'ডাউনলোড হচ্ছে' : `ডাউনলোড হচ্ছে, ${percent}%`),
    stopping: 'বন্ধ হচ্ছে',
    failed: 'ব্যর্থ',
    paused: '“আবার চেষ্টা করুন”-এর অপেক্ষায়',
    notHere: 'এই কম্পিউটারে নয়',
    // Hearing
    hearHere: 'এই কম্পিউটারেই কথা চেনে',
    hearHereStation: 'স্পিকার নিজেই কথা চেনে',
    hearBy: (name: string) => `“${name}” কথা চেনে`,
    hearCloud: (name: string) => (name ? `ক্লাউডে কথা চেনা হয়, ${name}` : 'ক্লাউডে কথা চেনা হয়'),
    hearYandex: 'স্পিকারের ক্লাউড কথা চেনে',
    hearNone: 'এখন কেউ কথা চেনে না',
    // Model
    whereHearing: 'কোথায় কথা চেনা হয়',
    whereVoice: 'কোথায় ভয়েস শোনা যায়',
    whereModel: 'কোথায় মডেল ভাবে',
    whereAbout: 'বাছাই করা ডিভাইস সংযুক্ত থাকা পর্যন্ত কাজ করে। সংযোগ না থাকলে বাড়ি পরেরটা নেয়।',
    whereHome: 'বাড়ি যেমন ঠিক করে',
    whereHomeSub: '“ডিভাইস”-এ Turbo-র ক্রম অনুযায়ী',
    whereNow: 'এখন কাজ করছে',
    whereAway: 'সংযুক্ত নয়',
    modelAuto: (provider: string) => `${provider}, দ্রুত ও স্মার্ট মডেল DuoWave নিজেই বাছে`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, দ্রুত ${fast}, স্মার্ট ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `${fastProvider}-এ দ্রুত, ${smartProvider}-এ স্মার্ট`,
    modelEnv: (title: string, model: string) => `লঞ্চ সেটিংস থেকে: ${title}, ${model}`,
    modelNone: 'এখনও কোনো মডেল বাছাই হয়নি',
    // Voice
    speakHere: 'এই কম্পিউটারেই জোরে উত্তর দেয়',
    speakHereStation: 'স্পিকার নিজেই জোরে উত্তর দেয়',
    speakBy: (name: string) => `“${name}” জোরে উত্তর দেয়`,
    speakCloud: (name: string) => (name ? `ভয়েস আসে ক্লাউড থেকে, ${name}` : 'ভয়েস আসে ক্লাউড থেকে'),
    speakAlice: 'স্পিকারের ভয়েসে উত্তর দেয়',
    speakNone: 'এখন কেউ জোরে উত্তর দেয় না',
    // Agent
    agentBox: 'এই কম্পিউটারে নিজের Linux মেশিনে',
    agentElsewhere: 'এই কম্পিউটারের জন্য এখনো বিল্ট-ইন এজেন্ট নেই। নিজের এজেন্ট “এজেন্ট” পাতায় সংযুক্ত করতে পারেন।',
    // Connections
    connectedNone: 'এখনও কিছু সংযুক্ত নয়',
    connectedMore: (names: string, more: number) => `${names} ও আরো ${more}`,
    connectedCount: (n: number) => `${n}টি সংযুক্ত`,
    connectedZero: 'কোনোটিই নয়',
    // Devices
    count: (n: number) => (['এক', 'দুই', 'তিন', 'চার'][n - 1] ?? String(n)),
    hears: 'শোনে',
    thinks: 'ভাবে',
    speaks: 'বলে',
    thisComputer: 'এই কম্পিউটার',
    offline: (n: number) => `সংযুক্ত নয়: ${n}`,
    // This computer
    launchAtLogin: 'সাইন ইন করার সময় চালু হবে',
    launchAtLoginSub: 'DuoWave কম্পিউটারের সাথে চালু হয় ও ব্যাকগ্রাউন্ডে কাজ করে।',
    keepAwake: 'কম্পিউটার ঘুমাতে দেবেন না',
    keepAwakeSub: 'আপনি না থাকলেও এজেন্ট কাজ শেষ করে। স্ক্রিন অন্ধকার হতে পারে।',
};

export default bn;

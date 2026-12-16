// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const bn: PartialTranslation<typeof ru> = {
    reading: 'পড়া হচ্ছে…',
    // «How it learns»
    learnTitle: 'কীভাবে শেখে',
    learn: 'রাতে শেখে',
    learnAbout:
        'রাতে ঘুমের সময় ইভেন্ট লগে দেখা হয় আপনি কোথায় Sense বা কথোপকথনের উইন্ডো ঠিক করেছেন, আর উদাহরণ ও থ্রেশহোল্ডের পরিবর্তন খুঁজে বের করা হয় — সাধারণ নিয়মে, মডেল ছাড়াই। স্মৃতি → ঘুম থেকে এখনই একটা রাত চালু করা যায়।',
    learnOff: 'বন্ধ: Sense কোডে যা লেখা আছে তাই মতে সিদ্ধান্ত নেয়।',
    apply: 'নিজে থেকে খাটায়',
    applyAbout: 'রাতে যা পাওয়া যায় তা সঙ্গে সঙ্গে কাজে লাগে, আর এখান থেকে সরানো যায়। বন্ধ থাকলে — প্রতিটা “গ্রহণ করুন”-এর অপেক্ষায় থাকে।',
    onlySee: 'যিনি সেটিংস বদলাতে পারেন, শুধু তিনিই এটা বদলাতে পারেন।',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `সিদ্ধান্তের অপেক্ষায় · ${n}`,
    waitingAbout: 'গ্রহণ না হওয়া পর্যন্ত Sense এটা ব্যবহার করে না।',
    accept: 'গ্রহণ করুন',
    reject: 'প্রত্যাখ্যান করুন',
    acceptAll: 'সব গ্রহণ করুন',
    rejectAll: 'সব প্রত্যাখ্যান করুন',
    // «In use»
    inUseTitle: 'ব্যবহারে',
    noneInUse: 'এখনো কিছু নেই: Sense কোডে যা লেখা আছে তাই মতে সিদ্ধান্ত নেয়।',
    remove: 'সরান',
    reset: 'আগের মতো ফেরান',
    resetTitle: 'আগের মতো ফেরাবেন?',
    resetText:
        'এখন ব্যবহারে থাকা সব উদাহরণ ও থ্রেশহোল্ডের পরিবর্তন চলে যাবে, আর Sense আবার কোডে যা লেখা আছে তাই মতে সিদ্ধান্ত নেবে। সিদ্ধান্তের অপেক্ষায় থাকা জিনিসগুলো থেকে যাবে।',
    resetOk: 'ফেরান',
    // An example
    forSense: 'Sense',
    forWindow: 'কথোপকথনের উইন্ডো',
    rights: {
        self: 'নিজে উত্তর দেওয়া',
        new: 'এজেন্টের জন্য নতুন কাজ',
        work: 'যে কাজের কথা হচ্ছে সেখানে',
        take: 'বাড়িকে বলা হলো: নাও',
    },
    whys: {
        undone: 'কাজটা সঙ্গে সঙ্গে থামানো হলো',
        moved: 'কথাগুলো অন্য কাজে সরানো হলো',
        gave_away: 'মুখ নিজেই কাজটা দিয়ে দিল',
        asked_agent: 'এজেন্টকে চাওয়া হলো',
        again: 'ওয়েক ওয়ার্ড দিয়ে আবার বলা হলো',
    },
    // Thresholds
    thresholdsTitle: 'থ্রেশহোল্ড',
    thresholdsAbout:
        'এক রাতে থ্রেশহোল্ড সর্বোচ্চ ০.০৫ নড়ে, আর শেষবার সরার পর ২০টি সিদ্ধান্ত হলেই কেবল: এর উপরে ভুল বাছাই এটা বাড়ায়, ঠিক করা “নিজে” উত্তর এর সামান্য নিচে হলে এটা কমায়।',
    keys: {
        agent: 'এজেন্টকে দিন',
        small: (lang: string) => `ছোট মডেল · ${lang}`,
        seat: (lang: string) => `Sense আসন · ${lang}`,
    },
    keyAbout: {
        agent: 'নিজে থেকে কাজ এজেন্টকে দিতে Sense-কে কতটা নিশ্চিত হতে হবে।',
        small: 'ছোট মডেলের উত্তর টিকতে হলে সে কতটা নিশ্চিত হতে হবে।',
        seat: 'Sense আসনের মডেলের উত্তর টিকতে হলে সে কতটা নিশ্চিত হতে হবে।',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · কোডে ${code}` : `${now}, কোডের মতোই`),
    bounds: (min: string, max: string) => `${min} থেকে ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `থ্রেশহোল্ডের উপরে ভুল: ${wrong}, নিচে ঠিক করা: ${missed}, সিদ্ধান্ত: ${decisions}`,
    removeMove: (then: string) => `সরান — ফিরে যাবে ${then}`,
    // «Last 7 days»
    weekTitle: 'শেষ ৭ দিন',
    weekAbout: 'ইভেন্ট লগ থেকে।',
    picks: 'কথাগুলো কোথায় গেল',
    by: {
        sense: 'Sense',
        face: 'মুখ',
        reader: 'বাক্যাংশ পড়া',
        rules: 'নিয়ম',
    },
    decisions: 'Sense-এর সিদ্ধান্ত',
    corrections: 'সংশোধন',
    moved: 'কথা সরানো হয়েছে',
    receipts: 'কোনো ভিত্তি ছাড়াই “হয়ে গেছে” বলা',
    offers: 'এজেন্টকে দিতে প্রস্তাব করা',
    offersLine: (yes: number, no: number, late: number) => `হ্যাঁ ${yes} · না ${no} · দেরিতে ${late}`,
    window: 'কথোপকথনের উইন্ডো',
    windowLine: (taken: number, dropped: number, missed: number) => `নিয়েছে ${taken} · নেয়নি ${dropped} · ভুলভাবে ${missed}`,
};

export default bn;

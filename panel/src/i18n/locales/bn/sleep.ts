// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${plural(n, { one: 'কথোপকথন', other: 'কথোপকথন' })} ${n}`;

const bn: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `ম্যানুয়াল ঘুম · ${day}, ${time}`,
    nightAt: (day: string) => `${day} রাত`,
    running: 'চলছে…',
    rolledBack: 'ফিরিয়ে দেওয়া হয়েছে। যা করেছিল, সব আগের মতো হয়ে গেছে।',
    didNothing: 'কিছুই করেনি।',
    stateDone: 'হয়েছে',
    stateNothing: 'কোনো কাজ নেই',
    stateWaiting: 'অপেক্ষা করছে',
    stateFailed: 'ব্যর্থ',
    orderMerge: (said: string) => `ডুপ্লিকেট মিশ্রিত হয়েছে: ${said}`,
    orderClose: (said: string) => `আর এমন নয়: ${said}`,
    orderPast: (said: string) => `ইতিহাসে সরানো হয়েছে: ${said}`,
    orderDate: (said: string) => `«কাল»-এর বদলে তারিখ: ${said}`,
    orderAlias: (summary: string) => `অন্য নাম: ${summary}`,
    orderImportance: (said: string) => `গুরুত্ব নতুন করে হিসাব হয়েছে: ${said}`,
    orderRewrite: (said: string) => `নতুন করে লেখা হয়েছে: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `ডায়েরি: ${name} · ${day}`,
    homeSummary: (day: string) => `বাড়ির জন্য দিনের সারসংক্ষেপ · ${day}`,

    offTitle: 'প্রতিফলন বন্ধ আছে',
    offAbout:
        'চালু করলে রাতে স্মৃতি দিনের কথাবার্তা ভেবে দেখে: ডুপ্লিকেট মেশায়, পুরোনো বন্ধ করে আর দিনের একটা সারসংক্ষেপ লেখে। সকালে রিপোর্ট এখানে থাকে, আর যেকোনো পরিবর্তন ফিরিয়ে দেওয়া যায়।',
    turnOn: 'চালু করুন',
    nights: 'রাতগুলো',
    sleeping: 'ঘুম চলছে…',
    runNow: 'এখনই ঘুম চালান',
    sleepAt: (time: string, owner: string) => `${owner}-এর ঘড়ি অনুযায়ী ${time}-এ ঘুম শুরু হয়, যদি চালু কোনো অংশের কাজ থাকে।`,
    sleepingNow: 'এখন ঘুম চলছে।',
    pendingList: (n: number) => `প্রতিফলনের অপেক্ষায়: ${conversations(n)}।`,
    pickModel: 'স্মৃতির মডেল বেছে নিন',
    reading: 'পড়ছে…',
    noNights: 'এখনো কোনো রাত হয়নি। কথাবার্তা ছাড়া রাত কোনো কাজ ছাড়াই কেটে যায়।',
    unfinished: 'শেষ হয়নি',

    nightTitle: 'রাত',
    rollbackTitle: 'রাতটা ফিরিয়ে দেবেন?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'এই রাতে যা করা হয়েছে সব আগের মতো হয়ে যাবে, আর যা পড়া হয়েছিল পরের রাত আবার পড়বে।'
            : parts.length === 1
              ? `এই রাতে ঘুমের অংশ “${parts[0]}” যা করেছে সব আগের মতো হয়ে যাবে, আর যা পড়েছে পরের রাত আবার পড়বে।`
              : `এই রাতে ঘুমের অংশগুলো ${formatList(parts.map((part) => `“${part}”`))} যা করেছে সব আগের মতো হয়ে যাবে, আর যা পড়েছে পরের রাত আবার পড়বে।`,
    rollbackOk: 'ফিরিয়ে দিন',
    undone: 'ফিরিয়ে দেওয়া হয়েছে',
    undo: 'পূর্বাবস্থায় ফিরান',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `${from} থেকে`,
    headManual: (day: string) => `ম্যানুয়াল ঘুম, ${day}`,
    headNight: (day: string) => `${day} রাত`,
    runningSpan: (span: string) => `চলছে ${span}`,
    attempts: (n: number) => `চেষ্টা: ${n}`,
    thought: (n: number) => `ভেবে দেখা হয়েছে: ${conversations(n)}`,
    rollBackNight: 'রাতটা ফিরিয়ে দিন',
    rolledBackAt: (time: string) =>
        `${time}-এ রাতটা ফিরিয়ে দেওয়া হয়েছে। যা করেছিল সব আগের মতো হয়ে গেছে, আর যা পড়া হয়েছিল পরের রাত আবার পড়বে।`,
    parts: 'ঘুমের অংশগুলো',
    partsRunning: 'ঘুমের অংশগুলো এখনো কাজ করছে…',
    partsSilent: 'ঘুমের অংশগুলো কিছুই বলেনি।',
    orderGroup: (n: number) => `ক্রম · ${n}`,
    lessonsGroup: (n: number) => `কাজের শিক্ষা · ${n}`,
    lessonsAbout: 'কোনো শিক্ষা ফোল্ডারের কাজে তখনই ব্যবহৃত হয়, যখন সেটি গ্রহণ করা হয়। প্রত্যাখ্যাত শিক্ষা আর কখনো প্রস্তাব করা হয় না।',
    lessonAccept: 'গ্রহণ করুন',
    lessonReject: 'প্রত্যাখ্যান করুন',
    lessonWaits: 'সিদ্ধান্তের অপেক্ষায়',
    lessonAccepted: 'গৃহীত',
    lessonRejected: 'প্রত্যাখ্যাত',
    lessonClosed: 'আর এমন নয়',
    lessonNoFolder: 'ফোল্ডার আর নেই',
    notesGroup: (n: number) => `দিনের সারসংক্ষেপ · ${n}`,
    summaryOrDiary: 'সারসংক্ষেপ বা ডায়েরি',
    nextStep: 'উপসংহার, চরিত্রদের শিক্ষা আর আগামীকালের পরিকল্পনা প্রতিফলনের পরের ধাপে আসবে।',

    cloudTitle: 'ক্লাউডে ভাববে?',
    cloudText: (title: string) => `স্মৃতি যে কথাবার্তা ভেবে দেখে সেগুলো ${title}-এ যাবে। বাড়ির মডেল এতে চলে যায়।`,
    cloudOk: 'অনুমতি দিন',
    brainName: 'উত্তরের মডেল',
    nowThinking: (title: string, model: string, where: string) => `এখন ভাবছে ${title}, ${model}, ${where}`,
    whereCloud: 'ক্লাউডে। যা ভাবে সেটা সেখানেই যায়।',
    whereHome: 'বাড়িতে। বাইরে কিছুই যায় না।',
    noHomeModel: 'বাড়িতে কোনো মডেল নেই, তাই স্মৃতি অপেক্ষা করছে। তালিকা থেকে ক্লাউডের একটি বেছে নিন বা বাড়িতে একটি যোগ করুন।',
    noBrainModel: '«মডেল» পাতায় কোনো মডেল বেছে নেওয়া হয়নি, তাই স্মৃতি অপেক্ষা করছে।',
    modelGone: 'এই মডেল আর «মডেল» পাতায় নেই, তাই স্মৃতি অপেক্ষা করছে। অন্যটি বেছে নিন।',
    modelTitle: 'স্মৃতির মডেল',
    modelAbout:
        'স্মৃতির হয়ে ভাবে: রাতে প্রতিফলন, তারপর কথাবার্তা বিশ্লেষণ। এটি উত্তরের মডেল থেকে আলাদাভাবে বেছে নেওয়া হয়, বাড়িতে বা ক্লাউডে।',
    addHomeModel: 'বাড়ির মডেল «মডেল» পাতায় যোগ করা হয়: এই কম্পিউটারে Ollama বা LM Studio।',
    optionHome: 'নিজের, বাড়িতে',
    optionHomeIs: (title: string, model: string) => `নিজের, বাড়িতে: ${title}, ${model}`,
    optionBrain: 'উত্তরের মডেলের মতোই',
    optionBrainIs: (title: string, model: string) => `উত্তরের মডেলের মতোই: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'বাড়িতে',
    groupCloud: 'ক্লাউডে',
    notInBrain: (model: string) => `${model}: «মডেল» পাতায় নেই`,

    settingsTitle: 'ঘুম ও প্রতিফলন',
    waitingHere: 'স্মৃতির মডেলের জন্য অপেক্ষা করছে। উপরে «কীভাবে মনে রাখে»-তে সেটি বেছে নেওয়া হয়।',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `স্মৃতির মডেল ${title}, ${model}, ভাবে ${cloud ? 'ক্লাউডে' : 'বাড়িতে'}।`,
    sleepLabel: 'ঘুম',
    sleepAbout: (owner: string, zone: string | null) =>
        `রাতে, ${owner}-এর ঘড়ি অনুযায়ী শান্ত সময়ে${zone ? ` (${zone})` : ''}, যদি চালু কোনো অংশের কাজ থাকে।`,
    sleepTimeLabel: 'ঘুমের সময়',
    runNowTitle: 'এখনই ঘুম',
    runNowAbout: 'রাতের অপেক্ষা না করে ঘুম চালান।',
    runShort: 'চালান',
    reflection: 'প্রতিফলন',
    reflectionDefault: 'ডিফল্টে বন্ধ থাকে।',
    reflectionAbout:
        'রাতে দিনের কথাবার্তা ভেবে দেখে। সকালে রিপোর্ট থাকে «রাতের সারসংক্ষেপ»-এ, যেকোনো পরিবর্তন ফিরিয়ে দেওয়া যায়, আর পুরো রাতও ফেরানো যায়।',
    partOrder: 'ক্রম',
    partOrderAbout:
        'ডুপ্লিকেট মেশায়, পুরোনো বন্ধ করে, অন্য নাম যুক্ত করে, «কাল»-কে তারিখে বদলায়, অতীত ইতিহাসে সরায় আর গুরুত্ব নতুন করে হিসাব করে।',
    partDay: 'দিনের সারসংক্ষেপ',
    partDayAbout: 'বাড়ির জন্য একটা ছোট সারসংক্ষেপ লেখে আর যে চরিত্র কথা বলেছে তার ডায়েরিতে, তার নিজের গলায়, একটা এন্ট্রি লেখে।',
    workLessons: 'কাজের শিক্ষা',
    workLessonsDefault: 'ডিফল্টে বন্ধ থাকে।',
    workLessonsAbout:
        'রাতে দিনে কাজের ফোল্ডারে কী হয়েছে পড়ে আর শিক্ষা প্রস্তাব করে: এখানে টেস্ট কীভাবে চালায়, কোথায় ফাঁদ আছে, মানুষ কী ঠিক করেছে। সকালে «রাতের সারসংক্ষেপ»-এ সেগুলো গ্রহণ বা প্রত্যাখ্যান করা হয়।',
    senseLessons: 'Sense শেখে',
    senseLessonsDefault: 'ডিফল্টে বন্ধ থাকে।',
    senseLessonsAbout:
        'রাতে ইভেন্ট লগে দেখে আপনি কোথায় Sense আর কথোপকথনের উইন্ডো ঠিক করেছেন, আর উদাহরণ ও থ্রেশহোল্ড পরিবর্তন প্রস্তাব করে। সেগুলো গ্রহণ করা হয় সেটিংস → Sense-এ।',
    senseGroup: (n: number) => `Sense শেখে · ${n}`,
    senseAbout: 'যা পাওয়া গেছে তা তখনই ব্যবহৃত হয়, যখন সেটিংস → Sense-এ গ্রহণ করা হয় (বা সেখানে «নিজে থেকে প্রয়োগ» চালু থাকে)।',
    senseStates: {
        proposed: 'সিদ্ধান্তের অপেক্ষায়',
        applied: 'ব্যবহৃত হচ্ছে',
        rejected: 'প্রত্যাখ্যাত',
        removed: 'সরানো হয়েছে',
        reset: 'আগের মতো ফেরানো হয়েছে',
        rolled_back: 'ফিরিয়ে দেওয়া হয়েছে',
        gone: 'আর রাখা নেই',
    },
    senseWindow: 'উইন্ডো',
    nextStepShort: 'উপসংহার, চরিত্রদের শিক্ষা আর আগামীকালের পরিকল্পনা পরের ধাপে আসবে।',
};

export default bn;

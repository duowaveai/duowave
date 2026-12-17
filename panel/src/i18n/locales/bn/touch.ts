// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'ধাপ', other: 'ধাপ' });

const words: PartialTranslation<typeof ru> = {
    reading: 'পড়ছি…',
    notHere: 'স্ক্রিন নিয়ন্ত্রণ Apple silicon-ওয়ালা Mac-এ DuoWave অ্যাপে কাজ করে।',

    // Model
    modelSection: 'মডেল',
    modelTitle: 'Dexter-1',
    phaseOff: 'বন্ধ',
    phaseMissing: 'ডাউনলোড হয়নি',
    phaseInstalling: 'ডাউনলোড হচ্ছে',
    phaseReady: 'ডাউনলোড হয়েছে, কমান্ডের জন্য অপেক্ষায়',
    onDisk: (size: string) => `${size} ডিস্কে`,
    phaseStarting: 'চালু হচ্ছে',
    phaseRunning: 'চলছে',
    sleepTitle: 'মডেল ঘুমিয়ে পড়ে',
    sleepSub: 'ঘুমন্ত মডেল প্রায় ৪.২ GB মেমোরি ছেড়ে দেয়; ঘুমের পরের প্রথম কমান্ড চালু হওয়া পর্যন্ত অপেক্ষা করে, এক মিনিট পর্যন্ত।',
    sleepNeverSub: 'মডেল কখনো ঘুমায় না এবং প্রায় ৪.২ GB মেমোরি ধরে রাখে, তাই কমান্ড সঙ্গে সঙ্গে শুরু হয়।',
    sleepAfter: (minutes: number) => (minutes < 60 ? `${minutes} মিনিট কমান্ড ছাড়া থাকলে` : `${minutes / 60} ঘণ্টা কমান্ড ছাড়া থাকলে`),
    sleepNever: 'কখনো না',
    phaseFailed: 'চালু হয়নি',
    download: (size: string) => `ডাউনলোড, ${size}`,
    phaseOutdated: 'নতুন সংস্করণ এসেছে',
    update: (size: string) => `আপডেট, ${size}`,
    updateNote: (size: string) => `Dexter-এর নতুন সংস্করণ এসেছে। মডেল আগে থেকেই ডিস্কে আছে: শুধু তার প্রোগ্রামগুলো নামবে, ${size}।`,
    cancel: 'বাতিল',
    retry: 'আবার চেষ্টা করুন',
    stepChecking: 'কম্পিউটার পরীক্ষা হচ্ছে',
    stepServer: "Dexter সার্ভারের পরিবেশ তৈরি হচ্ছে",
    stepClient: "Dexter ক্লায়েন্টের পরিবেশ তৈরি হচ্ছে",
    stepModel: (got: string, total: string) => `মডেল ডাউনলোড হচ্ছে: ${total}-এর ${got}`,
    stepVerifying: 'ফাইল যাচাই হচ্ছে',
    downloadNote: (size: string) =>
        `শুধু Dexter-1 ও তার পরিবেশ নামবে, ${size}। শোনা, ভয়েস আর চিন্তা — DuoWave-এ যেগুলো আগে থেকে বেছে নেওয়া। মডেল চলাকালীন প্রায় ৪.২ GB মেমোরি নেয়; কমান্ড না থাকলে ঘুমিয়ে পড়ে — কখন, তা নিচে বেছে নেওয়া যায়।`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB মেমোরি`,
    machineChip: 'Mac',
    checkAgain: 'আবার পরীক্ষা করুন',
    notThisMac: 'এই কম্পিউটারে নয়: স্ক্রিন নিয়ন্ত্রণের জন্য Apple silicon-ওয়ালা Mac লাগবে।',
    lowMemory: 'মেমোরি কম: ৮ GB বা বেশি লাগবে।',
    tightOn: 'তবু চালু করুন',
    tightText: (memory: number) => `মেমোরি টাইট, ${memory} GB: স্ক্রিন নিয়ন্ত্রণ চালু হবে, কিন্তু অন্য প্রোগ্রামগুলো চাপ পাবে।`,
    paused: 'Dexter সার্ভার পাঁচ মিনিটে তিনবার বন্ধ হয়ে গেছে এবং অপেক্ষা করছে।',
    remove: 'মডেল সরান',
    removeAsk: 'Dexter-1 মডেল সরাবেন?',
    removeText: 'মডেল আর তার পরিবেশ চলে যাবে। ফেরাতে আবার ডাউনলোড করতে হবে।',

    // Permissions
    permissionsSection: 'macOS-এর অনুমতি',
    accessibility: 'অ্যাক্সেসিবিলিটি',
    accessibilitySub: 'অন্য প্রোগ্রামে ক্লিক ও টাইপ করা।',
    screen: 'স্ক্রিন রেকর্ডিং',
    screenSub: 'কোথায় ক্লিক করতে হবে বুঝতে স্ক্রিন দেখা।',
    allowed: 'অনুমোদিত',
    allow: 'অনুমতি দিন',
    permissionHint: 'সিস্টেম না জিজ্ঞেস করলে, খোলা সিস্টেম সেটিংসে DuoWave চালু করুন। স্ক্রিন রেকর্ডিং DuoWave আবার চালু হওয়ার পরে কাজ করতে পারে।',

    // Shared with DuoWave
    sharedSection: 'DuoWave-এর সঙ্গে শেয়ার্ড',
    thinkingTitle: 'স্ক্রিনের জন্য চিন্তা',
    thinkingNone: 'কোনো মডেল বেছে নেওয়া হয়নি: «মডেল»-এ একটি বেছে নিন।',
    online: 'ইন্টারনেটে',
    noPictures: 'এই মডেল ছবি দেখতে পায় না। স্ক্রিন নিয়ন্ত্রণের জন্য এমন মডেল লাগবে যা পারে।',
    hearingVoice: 'শোনা আর উত্তরের ভয়েস',
    hearingVoiceSub: '«ভয়েস ও শোনা»-র মতোই।',
    open: 'খুলুন',

    // How to call it
    callSection: 'কীভাবে ডাকবেন',
    keyTitle: 'নিজের কী',
    keySub: 'চেপে ধরে বলুন: কথাটা সঙ্গে সঙ্গে স্ক্রিনের কমান্ড হয়ে যায়।',
    keyChange: 'বদলান',
    keyTaken: 'এই কী অন্য প্রোগ্রাম ধরে রেখেছে: অন্যটি বেছে নিন।',
    keyUnreadable: 'এটা কী হিসেবে পড়া যাচ্ছে না: অন্যটি বেছে নিন।',
    voiceTitle: 'ভয়েসে',
    voiceSub: '«কম্পিউটারে» দিয়ে শুরু করুন: «কম্পিউটারে নোটস খোলো»। অথবা «ভয়েসে নিয়ন্ত্রণ» চাপুন: «থামুন» না বলা পর্যন্ত প্রতিটি কথা কমান্ড হবে।',
    listen: 'ভয়েসে নিয়ন্ত্রণ',
    listeningTitle: 'কমান্ডের জন্য শুনছে',
    listeningSub: 'প্রতিটি কথা স্ক্রিনের কমান্ড। শেষ করতে «থামুন» বলুন বা বোতাম চাপুন।',
    listenStop: 'থামুন',
    listenOnTitle: 'কমান্ডের পরেও শুনতে থাকুন',
    listenOnSub: 'ভয়েসে কমান্ড দেওয়ার পর মাইক্রোফোন চালু থাকে। স্ক্রিন কাজ করার সময় আপনি সেটা শুধরে দিতে পারেন, «কী করছ?» জিজ্ঞেস করতে পারেন বা «তারপর …» বলতে পারেন। শেষ করতে «থামুন» বলুন।',
    aloudTitle: 'ভয়েসে উত্তর দিন',
    aloudSub: 'স্ক্রিন তার উত্তর জোরে বলে। বন্ধ করলে উত্তরগুলো আইল্যান্ডে দেখা যায়, আর কাজ শেষ হলে একটি নোটিফিকেশন আসে।',
    commandTitle: 'বা লিখুন',
    commandPlaceholder: 'যেমন: নোটস খোলো আর «রুট কিনতে হবে» নামে একটি নোট বানাও',
    commandGo: 'করুন',
    commandTry: 'না চেপে দেখুন',
    commandTryHint: 'আসল স্ক্রিনে এক ধাপ: মডেল কী চাপত, তা স্ক্রিনে চিহ্নিত হবে, কিছুই চাপা হবে না',

    // Safety
    safetySection: 'নিরাপত্তা',
    mayTitle: 'স্ক্রিনে কী করা যাবে',
    maySub: 'পাঠানো, কেনা বা মোছা: শুধু আপনার «হ্যাঁ»-তে।',
    whoTitle: 'কে ভয়েসে ডাকতে পারবে',
    whoValue: 'শুধু আপনি',
    whoStations: 'আপনি আর বাড়ির স্পিকার',
    whoSub: 'এই Mac থেকে: নিজের কী, বোতাম আর «কম্পিউটারে …» কথায়। স্পিকার থেকে নয়।',
    whoStationsSub: 'এই Mac আর বাড়ির স্পিকার থেকে: «Alice, কম্পিউটারে …»।',
    whoStationsWarn: 'ভয়েস এখনো আলাদা করা যায় না: স্পিকারের কাছে যে কেউ স্ক্রিনকে কমান্ড দিতে পারবে।',
    phonesTitle: 'ফোন',
    phonesSub: "বাড়ির ফোন থেকে ভয়েসে স্ক্রিনে কমান্ড, বাড়িতে আর বাইরে। পাঠানো, কেনা বা মোছা শুধু এই Mac-এ।",

    // A work acts
    actingTitle: 'DuoWave স্ক্রিন নিয়ন্ত্রণ করছে',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} হয়েছে` : line),
    actingStarted: 'শুরু হচ্ছে',
    stop: 'থামান',
    escapeHint: 'Escape বা আপনার মাউসও থামায়।',

    // The rights sheet
    rightAct: 'ক্লিক ও টাইপ',
    rightActSub: 'যে অ্যাপের নিচে নিজের নিয়ম নেই।',
    rightOpen: 'অ্যাপ খোলা',
    rightDangerous: 'পাঠানো, কেনা, মোছা',
    rightDangerousSub: 'শুধু DuoWave উইন্ডোতে আপনার «হ্যাঁ»-তে: কখনো ভয়েসে নয়, কখনো পিলে নয়।',
    rightOnline: 'ইন্টারনেটে মডেলকে স্ক্রিন দেখানো',
    rightOnlineSub: 'চিন্তা এই Mac-এর বাইরে চললে স্ক্রিনশট সেখানে যায়।',
    passwords: 'পাসওয়ার্ড আর কার্ডের তথ্য',
    passwordsSub: 'শুধু আপনিই লিখবেন।',
    never: 'কখনো না',
    appsTitle: 'অ্যাপ',
    appsNone: '«…-এ ক্লিক ও টাইপ?» প্রশ্নের উত্তরে «সবসময়» বললে এখানে একটি নিয়ম আসবে। প্রশ্নটি আসে যখন «ক্লিক ও টাইপ» «জিজ্ঞেস করুন» থাকে।',
    appRemove: 'সরান',
    neverApps: 'DuoWave, Keychain Access আর Passwords: কখনো না, শিটে যা-ই থাকুক।',
    limitsTitle: 'সীমা',
    steps: 'এক কমান্ডের ধাপ',
    minutes: 'এক কমান্ডের মিনিট',

    // The key
    keyWindow: 'স্ক্রিন নিয়ন্ত্রণের কী',
    keyRecord: 'রেকর্ড করুন',
    keyPress: 'কম্বিনেশন চাপুন',
    keyCancel: 'বাতিল',
    keyNeedsModifier: '⌃, ⌥ বা ⌘-সহ কম্বিনেশন লাগবে।',
    keyUnknown: 'এই কী নেওয়া যায় না।',
    keyDefault: (label: string) => `আগের মতো: ${label}`,
    keyHint: 'বলার সময় চেপে ধরুন। ছাড়লেই DuoWave শুরু করে।',

    // The switch
    onTitle: 'এই Mac-এ স্ক্রিন নিয়ন্ত্রণ',
    onSub: 'আপনার কমান্ডে DuoWave স্ক্রিনে ক্লিক ও টাইপ করে। Dexter-1 মডেল এই Mac-এ চলে।',
    experimental: 'পরীক্ষামূলক ফিচার',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'কমান্ডের ধাপ',
    notesTitle: 'অ্যাপের জন্য নোট',
    notesSub: 'অ্যাপে কাজ করার সময় DuoWave যে নির্দেশগুলো পড়ে।',
    notesHint: 'প্রতিটি লাইন একটি নোট, প্রতি অ্যাপে সর্বোচ্চ পাঁচটি। নোট «স্ক্রিনে কী করা যাবে»-এর প্রশ্ন বদলায় না।',
    notesNoApps: 'DuoWave কোনো অ্যাপে কাজ করে আর আপনি «সবসময়» বললে সেগুলো এখানে আসবে।',
    notesPlaceholder: 'যেমন: শুধু ব্যক্তিগত চ্যাটে উত্তর দাও',
    notesSave: 'সংরক্ষণ',
    notesCancel: 'বাতিল',
    notesDelete: 'নোট মুছুন',
    notesWith: 'নোটসহ',
    notesAdd: 'অ্যাপ যোগ করুন',
    notesPick: 'একটি অ্যাপ বেছে নিন',
    // The layer over the screen: the question in place
};

export default words;

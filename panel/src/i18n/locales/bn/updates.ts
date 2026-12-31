// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'দুটি ডিভাইস আপডেট হবে', 3: 'তিনটি ডিভাইস আপডেট হবে', 4: 'চারটি ডিভাইস আপডেট হবে' };

export default {
    lead: 'কোন ডিভাইসে কোন সংস্করণ আছে।',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `সংস্করণ ${version} বেরিয়েছে`,
    urgent: (version: string) => `জরুরি আপডেট ${version}`,
    will: (names: string, _several: boolean) => `আপডেট হবে: ${names}`,
    willCount: (n: number) => WILL[n] ?? (n === 1 ? 'একটি ডিভাইস আপডেট হবে' : `${n}টি ডিভাইস আপডেট হবে`),
    now: (version: string) => `এখন আছে ${version}`,
    whatsNew: 'নতুন কী আছে',
    whatsNewIn: (version: string) => `${version}-এ নতুন কী আছে`,
    whatsNewHere: 'এই সংস্করণে নতুন কী আছে',
    all: 'সব আপডেট করুন',
    one: 'আপডেট করুন',
    onlyOwner: 'শুধু মালিক আপডেট করতে পারেন।',
    urgentAuto: 'এতে একটি গুরুত্বপূর্ণ সমস্যা ঠিক করা হয়েছে। DuoWave এক ঘণ্টার মধ্যে নিজেই এটি ইনস্টল করবে, চাইলে এখনই করতে পারেন।',
    urgentManual: 'এতে একটি গুরুত্বপূর্ণ সমস্যা ঠিক করা হয়েছে। যত তাড়াতাড়ি পারেন ইনস্টল করুন।',

    // An update goes
    goes: (version: string) => `${version} ইনস্টল হচ্ছে`,
    doneOf: (done: number, total: number) => `${total}টির মধ্যে ${done}টি`,
    left: { mac: 'শুধু Mac বাকি আছে', computer: 'শুধু কম্পিউটার বাকি আছে', speaker: 'শুধু স্পিকার বাকি আছে' },
    inTurn: 'ডিভাইসগুলো একটার পর একটা আপডেট হচ্ছে',

    // Everything is fresh
    fresh: 'সব আপডেট করা আছে',
    version: (version: string) => `সংস্করণ ${version}`,
    newest: (checked: string) => `এর চেয়ে নতুন কিছু নেই। ${checked}`,
    checkedToday: (time: string) => `আজ ${time}-এ চেক করা হয়েছে`,
    checkedYesterday: (time: string) => `গতকাল ${time}-এ চেক করা হয়েছে`,
    checkedOn: (day: string, time: string) => `${day}, ${time}-এ চেক করা হয়েছে`,
    checking: 'নতুন সংস্করণ আছে কি না দেখা হচ্ছে',
    check: 'চেক করুন',
    notRead: 'নতুন সংস্করণের খোঁজ নেওয়া যায়নি',
    notReadYet: 'নতুন সংস্করণের খোঁজ এখনো নেওয়া হয়নি',
    noFeed: 'এখানে নতুন সংস্করণের খোঁজ নেওয়া হয় না',
    noFeedSub: 'কোথা থেকে নিতে হবে, তা ঠিক করা নেই।',

    // The computer sleeps
    asleep: (name: string) => `${name} ঘুমিয়ে আছে`,
    speakerWaits: 'আপডেট হতে স্পিকার এর অপেক্ষায় আছে।',
    later: 'জেগে উঠলে আপডেট নিজে থেকেই শুরু হবে।',
    itself: 'জেগে উঠলে এটি আপডেট হবে।',
    wake: { mac: 'Mac জাগান', computer: 'কম্পিউটার জাগান' },
    waking: 'জাগানো হচ্ছে…',
    notWoke: { mac: 'Mac জেগে ওঠেনি। অনলাইনে এলে আপডেট নিজে থেকেই শুরু হবে।', computer: 'কম্পিউটার জেগে ওঠেনি। অনলাইনে এলে আপডেট নিজে থেকেই শুরু হবে।' },
    whenAwake: 'জেগে উঠলে আপডেট করুন',
    callOff: 'বাতিল করুন',

    // It did not go in
    failed: 'নতুন সংস্করণ ইনস্টল হয়নি',
    retry: 'আবার চেষ্টা করুন',

    // Only by hand
    byHand: 'এখান থেকে এটি ইনস্টল করা যায় না। কী করতে হবে, তা ডিভাইসের পাশে লেখা আছে।',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'ক্রম অনুযায়ী ডিভাইস',
    devices: 'ডিভাইস',
    fromTo: (from: string, to: string) => `${from} থেকে ${to}`,
    only: { itself: 'নতুন সংস্করণ ডাউনলোড করবে', mac: 'Mac থেকে নতুন সংস্করণ নেবে', computer: 'কম্পিউটার থেকে নতুন সংস্করণ নেবে' },
    first: { itself: 'সবার আগে, নতুন সংস্করণ ডাউনলোড করবে', speaker: 'সবার আগে, নতুন সংস্করণ ডাউনলোড করবে', mac: 'সবার আগে, Mac থেকে নতুন সংস্করণ নেবে', computer: 'সবার আগে, কম্পিউটার থেকে নতুন সংস্করণ নেবে' },
    next: { itself: 'এরপর, নতুন সংস্করণ ডাউনলোড করবে', mac: 'এরপর, Mac থেকে নতুন সংস্করণ নেবে', computer: 'এরপর, কম্পিউটার থেকে নতুন সংস্করণ নেবে' },
    short: { first: 'প্রথমে', firstSpeaker: 'প্রথমে', next: 'এরপর' },
    waits: 'নিজের পালার অপেক্ষায় আছে',
    waitsFor: { mac: 'Mac-এর অপেক্ষায় আছে', computer: 'কম্পিউটারের অপেক্ষায় আছে' },
    downloads: 'নতুন সংস্করণ ডাউনলোড করছে',
    sends: { mac: 'Mac একে নতুন সংস্করণ পাঠাচ্ছে', computer: 'কম্পিউটার একে নতুন সংস্করণ পাঠাচ্ছে' },
    installs: 'নতুন সংস্করণ ইনস্টল করছে',
    restarts: 'আবার চালু হচ্ছে',
    tries: 'নতুন সংস্করণ চালিয়ে দেখছে',
    done: 'হয়ে গেছে',
    sleeps: 'ঘুমিয়ে আছে',
    sleepsLater: 'ঘুমিয়ে আছে, জেগে উঠলে আপডেট হবে',
    unknown: 'অফলাইন',

    // Under the list
    willRestart: 'আপডেটের সময় DuoWave আবার চালু হবে।',
    willRestartEach: 'আপডেটের সময় প্রতিটি ডিভাইসে DuoWave আবার চালু হবে।',
    keepOn: { mac: 'আপডেট চলার সময় Mac বন্ধ করবেন না।', computer: 'আপডেট চলার সময় কম্পিউটার বন্ধ করবেন না।' },
    goesBack: (version: string) => `নতুন সংস্করণ স্পিকারে চালু না হলে স্পিকার নিজেই ${version}-এ ফিরে যাবে।`,
    whyFirst: { mac: 'স্পিকারকে নতুন সংস্করণ দেয় Mac, তাই Mac আগে আপডেট হয়।', computer: 'স্পিকারকে নতুন সংস্করণ দেয় কম্পিউটার, তাই কম্পিউটার আগে আপডেট হয়।' },
    phoneApp: (store: string) => `ফোনের অ্যাপ আপডেট হয় ${store} থেকে।`,
    trialTrying: (version: string, until: string) => `স্পিকার ${until} পর্যন্ত ${version} সংস্করণ চালিয়ে দেখছে। এটি চালু না হলে স্পিকার নিজেই আগের সংস্করণে ফিরে যাবে।`,
    trialWaiting: 'নতুন সংস্করণ পরীক্ষায় পাশ করেছে। স্পিকার চুপ হলে DuoWave কয়েক সেকেন্ডের জন্য আবার চালু হবে।',
    trialStuck: (version: string, why: string) => `সংস্করণ ${version} কাজ করছে, কিন্তু স্পিকারে সেভ হয়নি। ${why}`,
    trialAppsPaused: 'পরীক্ষার সময় স্পিকারের অ্যাপগুলো বন্ধ থাকে, পরে নিজে থেকেই চালু হবে।',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'এখনই চেক করা', auto: 'স্পিকার নিজে থেকেই আপডেট করা', alone: { mac: 'Mac ছাড়া এটি আপডেট করা', computer: 'কম্পিউটার ছাড়া এটি আপডেট করা' }, notes: 'এই সংস্করণে নতুন কী আছে' },
    checkNow: 'এখনই চেক করুন',
    auto: 'স্পিকার নিজে থেকেই আপডেট করুন',
    autoSub: { mac: 'আপডেট হওয়ার পরে Mac নিজেই স্পিকারকে নতুন সংস্করণ দেবে', computer: 'আপডেট হওয়ার পরে কম্পিউটার নিজেই স্পিকারকে নতুন সংস্করণ দেবে' },
    alone: { mac: 'Mac ছাড়া স্পিকার আপডেট করুন', computer: 'কম্পিউটার ছাড়া স্পিকার আপডেট করুন' },
    aloneSub: 'স্পিকার নিজেই নতুন সংস্করণ ডাউনলোড করবে',
    aloneTitle: { mac: 'Mac ছাড়া স্পিকার আপডেট করবেন?', computer: 'কম্পিউটার ছাড়া স্পিকার আপডেট করবেন?' },
    aloneText: {
        mac: 'সাধারণত Mac স্পিকারকে নতুন সংস্করণ দেয়। Mac ছাড়া স্পিকার নিজেই সেটি ডাউনলোড করবে, তার স্বাক্ষর যাচাই করবে আর চালিয়ে দেখবে। নতুন সংস্করণ চালু না হলে স্পিকার আগেরটিতে ফিরে যাবে। Mac অনলাইনে এলে সেখানেও DuoWave আপডেট করুন।',
        computer: 'সাধারণত কম্পিউটার স্পিকারকে নতুন সংস্করণ দেয়। কম্পিউটার ছাড়া স্পিকার নিজেই সেটি ডাউনলোড করবে, তার স্বাক্ষর যাচাই করবে আর চালিয়ে দেখবে। নতুন সংস্করণ চালু না হলে স্পিকার আগেরটিতে ফিরে যাবে। কম্পিউটার অনলাইনে এলে সেখানেও DuoWave আপডেট করুন।',
    },

    // The strip over a place
    strip: 'DuoWave-এর নতুন সংস্করণ',
    about: (name: string, what: string) => `${name}: ${what}`,
    open: 'বিস্তারিত',
    hide: 'পরের সংস্করণ পর্যন্ত লুকান',
};

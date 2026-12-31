// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'دو ڈیوائسز اپ ڈیٹ ہوں گی', 3: 'تین ڈیوائسز اپ ڈیٹ ہوں گی', 4: 'چار ڈیوائسز اپ ڈیٹ ہوں گی' };

export default {
    lead: 'کس ڈیوائس پر کون سا ورژن ہے۔',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `ورژن ${version} آ گیا ہے`,
    urgent: (version: string) => `فوری اپ ڈیٹ ${version}`,
    will: (names: string, several: boolean) => (several ? `اپ ڈیٹ ہوں گے: ${names}` : `اپ ڈیٹ ہوگا: ${names}`),
    willCount: (n: number) => WILL[n] ?? (n === 1 ? 'ایک ڈیوائس اپ ڈیٹ ہوگی' : `${n} ڈیوائسز اپ ڈیٹ ہوں گی`),
    now: (version: string) => `اس وقت ${version} ہے`,
    whatsNew: 'نیا کیا ہے',
    whatsNewIn: (version: string) => `${version} میں نیا کیا ہے`,
    whatsNewHere: 'اس ورژن میں نیا کیا ہے',
    all: 'سب اپ ڈیٹ کریں',
    one: 'اپ ڈیٹ کریں',
    onlyOwner: 'اپ ڈیٹ صرف مالک کر سکتا ہے۔',
    urgentAuto: 'اس میں ایک اہم مسئلہ ٹھیک کیا گیا ہے۔ DuoWave اسے ایک گھنٹے کے اندر خود انسٹال کر لے گا، آپ چاہیں تو ابھی کر لیں۔',
    urgentManual: 'اس میں ایک اہم مسئلہ ٹھیک کیا گیا ہے۔ جتنی جلدی ہو سکے اسے انسٹال کریں۔',

    // An update goes
    goes: (version: string) => `${version} انسٹال ہو رہا ہے`,
    doneOf: (done: number, total: number) => `${total} میں سے ${done}`,
    left: { mac: 'صرف Mac باقی ہے', computer: 'صرف کمپیوٹر باقی ہے', speaker: 'صرف اسپیکر باقی ہے' },
    inTurn: 'ڈیوائسز باری باری اپ ڈیٹ ہو رہی ہیں',

    // Everything is fresh
    fresh: 'سب کچھ اپ ڈیٹ ہے',
    version: (version: string) => `ورژن ${version}`,
    newest: (checked: string) => `اس سے نیا کوئی نہیں۔ ${checked}`,
    checkedToday: (time: string) => `آج ${time} بجے چیک کیا گیا`,
    checkedYesterday: (time: string) => `کل ${time} بجے چیک کیا گیا`,
    checkedOn: (day: string, time: string) => `${day} کو ${time} بجے چیک کیا گیا`,
    checking: 'دیکھا جا رہا ہے کہ نیا ورژن ہے یا نہیں',
    check: 'چیک کریں',
    notRead: 'نئے ورژن چیک نہیں ہو سکے',
    notReadYet: 'نئے ورژن ابھی چیک نہیں کیے گئے',
    noFeed: 'یہاں نئے ورژن چیک نہیں کیے جاتے',
    noFeedSub: 'یہ نہیں بتایا گیا کہ انہیں کہاں سے لینا ہے۔',

    // The computer sleeps
    asleep: (name: string) => `${name} سو رہا ہے`,
    speakerWaits: 'اسپیکر اپ ڈیٹ ہونے کے لیے اس کا انتظار کر رہا ہے۔',
    later: 'جاگنے پر اپ ڈیٹ خود شروع ہو جائے گی۔',
    itself: 'جاگنے پر یہ اپ ڈیٹ ہو جائے گا۔',
    wake: { mac: 'Mac کو جگائیں', computer: 'کمپیوٹر کو جگائیں' },
    waking: 'جگایا جا رہا ہے…',
    notWoke: { mac: 'Mac نہیں جاگا۔ آن لائن ہونے پر اپ ڈیٹ خود شروع ہو جائے گی۔', computer: 'کمپیوٹر نہیں جاگا۔ آن لائن ہونے پر اپ ڈیٹ خود شروع ہو جائے گی۔' },
    whenAwake: 'جاگنے پر اپ ڈیٹ کریں',
    callOff: 'منسوخ کریں',

    // It did not go in
    failed: 'نیا ورژن انسٹال نہیں ہوا',
    retry: 'دوبارہ کوشش کریں',

    // Only by hand
    byHand: 'اسے یہاں سے انسٹال نہیں کیا جا سکتا۔ کیا کرنا ہے، یہ ڈیوائس کے ساتھ لکھا ہے۔',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'ڈیوائسز باری کے حساب سے',
    devices: 'ڈیوائسز',
    fromTo: (from: string, to: string) => `${from} سے ${to} پر`,
    only: { itself: 'نیا ورژن ڈاؤن لوڈ کرے گا', mac: 'Mac سے نیا ورژن لے گا', computer: 'کمپیوٹر سے نیا ورژن لے گا' },
    first: { itself: 'سب سے پہلے، نیا ورژن ڈاؤن لوڈ کرے گا', speaker: 'سب سے پہلے، نیا ورژن ڈاؤن لوڈ کرے گا', mac: 'سب سے پہلے، Mac سے نیا ورژن لے گا', computer: 'سب سے پہلے، کمپیوٹر سے نیا ورژن لے گا' },
    next: { itself: 'اس کے بعد، نیا ورژن ڈاؤن لوڈ کرے گا', mac: 'اس کے بعد، Mac سے نیا ورژن لے گا', computer: 'اس کے بعد، کمپیوٹر سے نیا ورژن لے گا' },
    short: { first: 'پہلے', firstSpeaker: 'پہلے', next: 'اس کے بعد' },
    waits: 'اپنی باری کا انتظار کر رہا ہے',
    waitsFor: { mac: 'Mac کا انتظار کر رہا ہے', computer: 'کمپیوٹر کا انتظار کر رہا ہے' },
    downloads: 'نیا ورژن ڈاؤن لوڈ کر رہا ہے',
    sends: { mac: 'Mac اسے نیا ورژن بھیج رہا ہے', computer: 'کمپیوٹر اسے نیا ورژن بھیج رہا ہے' },
    installs: 'نیا ورژن انسٹال کر رہا ہے',
    restarts: 'دوبارہ شروع ہو رہا ہے',
    tries: 'نیا ورژن آزما رہا ہے',
    done: 'ہو گیا',
    sleeps: 'سو رہا ہے',
    sleepsLater: 'سو رہا ہے، جاگنے پر اپ ڈیٹ ہوگا',
    unknown: 'آف لائن',

    // Under the list
    willRestart: 'اپ ڈیٹ کے دوران DuoWave دوبارہ شروع ہوگا۔',
    willRestartEach: 'اپ ڈیٹ کے دوران ہر ڈیوائس پر DuoWave دوبارہ شروع ہوگا۔',
    keepOn: { mac: 'جب تک اپ ڈیٹ چل رہی ہے، Mac بند نہ کریں۔', computer: 'جب تک اپ ڈیٹ چل رہی ہے، کمپیوٹر بند نہ کریں۔' },
    goesBack: (version: string) => `اگر نیا ورژن اسپیکر پر شروع نہ ہوا تو اسپیکر خود ${version} پر واپس چلا جائے گا۔`,
    whyFirst: { mac: 'اسپیکر کو نیا ورژن Mac دیتا ہے، اس لیے پہلے Mac اپ ڈیٹ ہوتا ہے۔', computer: 'اسپیکر کو نیا ورژن کمپیوٹر دیتا ہے، اس لیے پہلے کمپیوٹر اپ ڈیٹ ہوتا ہے۔' },
    phoneApp: (store: string) => `فون پر ایپ ${store} سے اپ ڈیٹ ہوتی ہے۔`,
    trialTrying: (version: string, until: string) => `اسپیکر ${until} تک ورژن ${version} آزما رہا ہے۔ اگر یہ شروع نہ ہوا تو اسپیکر خود پچھلے ورژن پر واپس چلا جائے گا۔`,
    trialWaiting: 'نیا ورژن آزمائش میں کامیاب رہا۔ جب اسپیکر خاموش ہوگا تو DuoWave چند سیکنڈ کے لیے دوبارہ شروع ہوگا۔',
    trialStuck: (version: string, why: string) => `ورژن ${version} کام کر رہا ہے، لیکن اسپیکر پر محفوظ نہیں ہوا۔ ${why}`,
    trialAppsPaused: 'آزمائش کے دوران اسپیکر کی ایپس بند ہیں، بعد میں وہ خود آن ہو جائیں گی۔',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'ابھی چیک کرنا', auto: 'اسپیکر کو خود بخود اپ ڈیٹ کرنا', alone: { mac: 'اسے Mac کے بغیر اپ ڈیٹ کرنا', computer: 'اسے کمپیوٹر کے بغیر اپ ڈیٹ کرنا' }, notes: 'اس ورژن میں نیا کیا ہے' },
    checkNow: 'ابھی چیک کریں',
    auto: 'اسپیکر خود بخود اپ ڈیٹ کریں',
    autoSub: { mac: 'اپ ڈیٹ ہونے کے بعد Mac خود اسپیکر کو نیا ورژن دے گا', computer: 'اپ ڈیٹ ہونے کے بعد کمپیوٹر خود اسپیکر کو نیا ورژن دے گا' },
    alone: { mac: 'Mac کے بغیر اسپیکر اپ ڈیٹ کریں', computer: 'کمپیوٹر کے بغیر اسپیکر اپ ڈیٹ کریں' },
    aloneSub: 'اسپیکر خود نیا ورژن ڈاؤن لوڈ کرے گا',
    aloneTitle: { mac: 'Mac کے بغیر اسپیکر اپ ڈیٹ کریں؟', computer: 'کمپیوٹر کے بغیر اسپیکر اپ ڈیٹ کریں؟' },
    aloneText: {
        mac: 'عام طور پر Mac اسپیکر کو نیا ورژن دیتا ہے۔ Mac کے بغیر اسپیکر اسے خود ڈاؤن لوڈ کرے گا، اس کے دستخط جانچے گا اور اسے آزمائے گا۔ اگر نیا ورژن شروع نہ ہوا تو اسپیکر پچھلے ورژن پر واپس چلا جائے گا۔ جب Mac آن لائن ہو تو اس پر بھی DuoWave اپ ڈیٹ کریں۔',
        computer: 'عام طور پر کمپیوٹر اسپیکر کو نیا ورژن دیتا ہے۔ کمپیوٹر کے بغیر اسپیکر اسے خود ڈاؤن لوڈ کرے گا، اس کے دستخط جانچے گا اور اسے آزمائے گا۔ اگر نیا ورژن شروع نہ ہوا تو اسپیکر پچھلے ورژن پر واپس چلا جائے گا۔ جب کمپیوٹر آن لائن ہو تو اس پر بھی DuoWave اپ ڈیٹ کریں۔',
    },

    // The strip over a place
    strip: 'DuoWave کا نیا ورژن',
    about: (name: string, what: string) => `${name}: ${what}`,
    open: 'تفصیلات',
    hide: 'اگلے ورژن تک چھپائیں',
};

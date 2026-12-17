// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'قدم', other: 'قدمیں' });

const words: PartialTranslation<typeof ru> = {
    reading: 'پڑھ رہا ہے…',
    notHere: 'اسکرین کنٹرول Apple silicon والے Mac پر DuoWave ایپ میں کام کرتا ہے۔',

    // Model
    modelSection: 'ماڈل',
    modelTitle: 'Dexter-1',
    phaseOff: 'بند',
    phaseMissing: 'ڈاؤن لوڈ نہیں ہوا',
    phaseInstalling: 'ڈاؤن لوڈ ہو رہا ہے',
    phaseReady: 'ڈاؤن لوڈ ہو گیا، کمانڈ تک سو رہا ہے',
    onDisk: (size: string) => `${size} ڈسک پر`,
    phaseStarting: 'شروع ہو رہا ہے',
    phaseRunning: 'چل رہا ہے',
    sleepTitle: 'ماڈل سو جاتا ہے',
    sleepSub: 'سوتا ہوا ماڈل تقریباً 4.2 GB حافظہ واپس دیتا ہے؛ نیند کے بعد پہلی کمانڈ اس کے شروع ہونے کا انتظار کرتی ہے، ایک منٹ تک۔',
    sleepNeverSub: 'ماڈل کبھی نہیں سوتا اور تقریباً 4.2 GB حافظہ پکڑے رہتا ہے، اس لیے کمانڈیں فوراً شروع ہوتی ہیں۔',
    sleepAfter: (minutes: number) => (minutes < 60 ? `${minutes} منٹ بغیر کمانڈ کے بعد` : `${minutes / 60} گھنٹے بغیر کمانڈ کے بعد`),
    sleepNever: 'کبھی نہیں',
    phaseFailed: 'شروع نہیں ہوا',
    download: (size: string) => `ڈاؤن لوڈ کریں، ${size}`,
    phaseOutdated: 'نئی ورژن آ گئی ہے',
    update: (size: string) => `اپ ڈیٹ کریں، ${size}`,
    updateNote: (size: string) => `Dexter کی نئی ورژن آ گئی ہے۔ ماڈل پہلے ہی ڈسک پر ہے: صرف اس کے پروگرامز اتریں گے، ${size}۔`,
    cancel: 'منسوخ کریں',
    retry: 'دوبارہ کوشش کریں',
    stepChecking: 'کمپیوٹر جانچ رہا ہے',
    stepServer: "Dexter سرور کا ماحول بنایا جا رہا ہے",
    stepClient: "Dexter کلائنٹ کا ماحول بنایا جا رہا ہے",
    stepModel: (got: string, total: string) => `ماڈل ڈاؤن لوڈ ہو رہا ہے: ${total} میں سے ${got}`,
    stepVerifying: 'فائلوں کی جانچ ہو رہی ہے',
    downloadNote: (size: string) =>
        `صرف Dexter-1 اور اس کا ماحول اترتا ہے، ${size}۔ سماعت، آواز اور سوچ وہی ہیں جو پہلے DuoWave میں چنی گئی ہیں۔ جب ماڈل کام کرتا ہے تو تقریباً 4.2 GB حافظہ لیتا ہے؛ بغیر کمانڈ کے وہ سو جاتا ہے، کب — نیچے چنا جاتا ہے۔`,
    machine: (chip: string, memory: number) => `${chip}، ${memory} GB حافظہ`,
    machineChip: 'Mac',
    checkAgain: 'دوبارہ جانچیں',
    notThisMac: 'اس کمپیوٹر پر نہیں: اسکرین کنٹرول کے لیے Apple silicon والا Mac چاہیے۔',
    lowMemory: 'حافظہ بہت کم ہے: 8 GB یا زیادہ چاہیے۔',
    tightOn: 'پھر بھی آن کریں',
    tightText: (memory: number) => `حافظہ کم ہے، ${memory} GB: اسکرین کنٹرول شروع ہو جائے گا، مگر دوسرے پروگراموں کو تکلیف ہو گی۔`,
    paused: 'Dexter سرور پانچ منٹ میں تین بار رک گیا اور انتظار کر رہا ہے۔',
    remove: 'ماڈل ہٹائیں',
    removeAsk: 'Dexter-1 ماڈل ہٹائیں؟',
    removeText: 'ماڈل اور اس کا ماحول چلا جائے گا۔ واپسی صرف نئے ڈاؤن لوڈ سے ہو گی۔',

    // Permissions
    permissionsSection: 'macOS اجازتیں',
    accessibility: 'Accessibility',
    accessibilitySub: 'دوسرے پروگراموں میں کلک اور ٹائپ کریں۔',
    screen: 'Screen Recording',
    screenSub: 'اسکرین دیکھ کر سمجھیں کہ کہاں کلک کرنا ہے۔',
    allowed: 'اجازت ہے',
    allow: 'اجازت دیں',
    permissionHint: 'اگر سسٹم نے نہیں پوچھا تو کھلنے والی System Settings میں DuoWave آن کریں۔ Screen Recording شاید DuoWave دوبارہ شروع ہونے کے بعد ہی کام کرے۔',

    // Shared with DuoWave
    sharedSection: 'DuoWave کے ساتھ مشترک',
    thinkingTitle: 'اسکرین کے لیے سوچ',
    thinkingNone: 'کوئی ماڈل نہیں چنا: «ماڈل» میں ایک چنیں۔',
    online: 'انٹرنیٹ پر',
    noPictures: 'یہ ماڈل تصویریں نہیں دیکھتا۔ اسکرین کنٹرول کے لیے ایسا ماڈل چاہیے جو دیکھتا ہو۔',
    hearingVoice: 'سماعت اور جواب کی آواز',
    hearingVoiceSub: 'وہی جو «آواز اور سماعت» میں ہیں۔',
    open: 'کھولیں',

    // How to call it
    callSection: 'اسے کیسے بلائیں',
    keyTitle: 'اس کی اپنی کلید',
    keySub: 'اسے دبائے رکھیں اور بولیں: جملہ فوراً اسکرین کے لیے کمانڈ بن جاتا ہے۔',
    keyChange: 'بدلیں',
    keyTaken: 'یہ کلید کوئی دوسرا پروگرام پکڑے ہوئے ہے: کوئی اور چنیں۔',
    keyUnreadable: 'یہ کلید جیسی نہیں لگتی: کوئی اور چنیں۔',
    voiceTitle: 'آواز سے',
    voiceSub: '«کمپیوٹر پر» سے شروع کریں: «کمپیوٹر پر، Notes کھولو»۔ یا «آواز سے کنٹرول» دبائیں: ہر جملہ کمانڈ بن جائے گا جب تک آپ «بس» نہ کہیں۔',
    listen: 'آواز سے کنٹرول',
    listeningTitle: 'کمانڈوں کے لیے سن رہا ہے',
    listeningSub: 'ہر جملہ اسکرین کے لیے کمانڈ ہے۔ ختم کرنے کے لیے «بس» کہیں یا بٹن دبائیں۔',
    listenStop: 'بس',
    listenOnTitle: 'کمانڈ کے بعد بھی سنتے رہیں',
    listenOnSub: 'آواز سے کمانڈ کے بعد مائیکروفون آن رہتا ہے۔ جب تک اسکرین کام کر رہی ہے، آپ اسے درست کر سکتے ہیں، «کیا کر رہے ہو؟» پوچھ سکتے ہیں یا «پھر …» کہہ سکتے ہیں۔ ختم کرنے کے لیے «بس» کہیں۔',
    aloudTitle: 'آواز میں جواب دیں',
    aloudSub: 'اسکرین اپنے جواب بول کر دیتی ہے۔ بند کرنے پر جواب آئی لینڈ پر دکھتے ہیں، اور کام ختم ہونے پر ایک اطلاع آتی ہے۔',
    commandTitle: 'یا لکھ دیں',
    commandPlaceholder: 'مثلاً: Notes کھولو اور «روٹی خریدنی ہے» نوٹ بناؤ',
    commandGo: 'کریں',
    commandTry: 'بغیر دبائے آزمائیں',
    commandTryHint: 'اصل اسکرین پر ایک قدم: ماڈل جہاں دباتا، وہاں نشان لگے گا، کچھ نہیں دبایا جائے گا',

    // Safety
    safetySection: 'حفاظت',
    mayTitle: 'اسکرین پر کیا جا سکتا ہے',
    maySub: 'بھیجنا، خریدنا یا مٹانا: صرف آپ کے «ہاں» سے۔',
    whoTitle: 'آواز سے کون بلا سکتا ہے',
    whoValue: 'صرف آپ',
    whoStations: 'آپ اور گھر کے اسپیکر',
    whoSub: 'اس Mac سے: اپنی کلید سے، بٹن سے اور «کمپیوٹر پر …» کے الفاظ سے۔ اسپیکر سے نہیں۔',
    whoStationsSub: 'اس Mac اور گھر کے اسپیکر سے: «Alice، کمپیوٹر پر …»۔',
    whoStationsWarn: 'آوازیں ابھی الگ نہیں پہچانی جاتیں: اسپیکر کے پاس کوئی بھی اسکرین کو کمانڈ دے سکتا ہے۔',
    phonesTitle: 'فونز',
    phonesSub: 'گھر کے فونز سے اسکرین کو آوازی کمانڈیں، گھر میں اور باہر سے۔ بھیجنا، خریدنا یا مٹانا صرف اس Mac پر۔',

    // A work acts
    actingTitle: 'DuoWave اسکرین کنٹرول کر رہا ہے',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} مکمل` : line),
    actingStarted: 'شروع ہو رہا ہے',
    stop: 'روکیں',
    escapeHint: 'Escape یا آپ کا اپنا ماؤس بھی اسے روکتا ہے۔',

    // The rights sheet
    rightAct: 'کلک اور ٹائپ',
    rightActSub: 'ان ایپوں میں جن کا نیچے اپنا اصول نہیں ہے۔',
    rightOpen: 'ایپیں کھولنا',
    rightDangerous: 'بھیجنا، خریدنا، مٹانا',
    rightDangerousSub: 'صرف DuoWave کی ونڈو میں آپ کے «ہاں» سے: کبھی آواز سے نہیں، کبھی پِل میں نہیں۔',
    rightOnline: 'انٹرنیٹ پر ماڈل کو اسکرین دکھانا',
    rightOnlineSub: 'جب سوچ اس Mac سے باہر چلے تو اسکرین کے تصویریں وہاں جاتی ہیں۔',
    passwords: 'پاس ورڈ اور کارڈ کی تفصیلات',
    passwordsSub: 'صرف آپ ہی ٹائپ کریں۔',
    never: 'کبھی نہیں',
    appsTitle: 'ایپیں',
    appsNone: 'جب آپ «… میں کلک اور ٹائپ؟» کے سوال کا جواب «ہمیشہ» دیں تو یہاں اصول آئے گا۔ سوال تب آتا ہے جب «کلک اور ٹائپ» «پوچھیں» پر ہو۔',
    appRemove: 'ہٹائیں',
    neverApps: 'DuoWave، Keychain Access اور Passwords: کبھی نہیں، شیٹ کچھ بھی کہے۔',
    limitsTitle: 'حدودیں',
    steps: 'ایک کمانڈ کے قدم',
    minutes: 'ایک کمانڈ کے منٹ',

    // The key
    keyWindow: 'اسکرین کنٹرول کی کلید',
    keyRecord: 'ریکارڈ کریں',
    keyPress: 'مجموعہ دبائیں',
    keyCancel: 'منسوخ کریں',
    keyNeedsModifier: '⌃، ⌥ یا ⌘ والا مجموعہ چاہیے۔',
    keyUnknown: 'یہ کلید نہیں لی جا سکتی۔',
    keyDefault: (label: string) => `جیسے پہلے تھا: ${label}`,
    keyHint: 'جب تک بولیں دبائے رکھیں۔ چھوڑا — DuoWave شروع کرتا ہے۔',

    // The switch
    onTitle: 'اس Mac پر اسکرین کنٹرول',
    onSub: 'DuoWave آپ کی کمانڈ سے اسکرین پر کلک اور ٹائپ کرتا ہے۔ Dexter-1 ماڈل اس Mac پر چلتا ہے۔',
    experimental: 'تجرباتی فیچر',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'کمانڈ کے قدم',
    notesTitle: 'ایپوں کے لیے نوٹس',
    notesSub: 'اشارے جو DuoWave ایپ میں کام کے دوران پڑھتا ہے۔',
    notesHint: 'ہر سطر ایک نوٹ ہے، ہر ایپ پر زیادہ سے زیادہ پانچ۔ نوٹس «اسکرین پر کیا جا سکتا ہے» کے سوالوں کی جگہ نہیں لیتے۔',
    notesNoApps: 'جب DuoWave ان میں کام کرے اور آپ «ہمیشہ» کہیں تو ایپیں یہاں آئیں گی۔',
    notesPlaceholder: 'مثلاً: صرف ذاتی چیٹوں میں جواب دو',
    notesSave: 'محفوظ کریں',
    notesCancel: 'منسوخ کریں',
    notesDelete: 'نوٹس مٹائیں',
    notesWith: 'نوٹس کے ساتھ',
    notesAdd: 'ایپ شامل کریں',
    notesPick: 'ایپ چنیں',
    // The layer over the screen: the question in place
};

export default words;

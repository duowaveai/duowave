// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const ur: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `”${name}“ کو روکیں؟`,
    blockText: 'یہ جواب دینا بند کر دے گی جب تک آپ اسے دوبارہ اجازت نہ دیں۔',
    blockOk: 'روکیں',
    addressUnknown: 'پتہ نامعلوم',
    lastSeen: (address, ago) => `${address} · ${ago} دیکھا گیا`,
    feedNoAnswer: (error) => `فیڈ نے جواب نہیں دیا: ${error}`,
    latestInstalled: 'تازہ ترین ورژن نصب ہے۔',
    installTitle: (version) => `ورژن ${version} نصب کریں؟`,
    installTextStation: 'DuoWave دوبارہ شروع ہو گا اور اسپیکر خود بخود دوبارہ جڑ جائے گا۔',
    installTextDevice: 'DuoWave دوبارہ شروع ہو گا اور پینل خود اس کا انتظار کرے گا۔',
    installTextFromComputer: 'جو کمپیوٹر اسپیکر چلاتا ہے وہی اسے نصب کرے گا: ترتیبات کی نقل لے گا، نیا ورژن RAM سے آزما کر DuoWave دوبارہ شروع کرے گا۔ اسپیکر خود بخود دوبارہ جڑ جائے گا۔',
    fromComputerStarted: 'کمپیوٹر اسپیکر پر نیا ورژن نصب کر رہا ہے — تقریباً ایک منٹ۔',
    installOk: 'نصب کریں',
    updates: 'اپڈیٹس',
    version: (version) => `ورژن ${version}`,
    urgent: 'فوری اپڈیٹ',
    urgentText: 'یہ اس ورژن میں کچھ اہم درست کرتا ہے۔',
    urgentAuto: 'DuoWave اسے ایک گھنٹے میں خود نصب کر لے گا؛ آپ ابھی بھی کر سکتے ہیں۔',
    urgentManual: 'اسے جتنی جلدی ہو سکے نصب کریں۔',
    availableVersion: 'ورژن دستیاب ہے: ',
    noFeed: 'ریلیز فیڈ سیٹ نہیں ہے: DuoWave اپڈیٹس نہیں جانچتا۔',
    checking: 'نیا ورژن جانچا جا رہا ہے…',
    noNewVersions: (ago: string) => `کوئی نیا ورژن نہیں، ${ago} دیکھا گیا`,
    notChecked: 'ابھی جانچا نہیں گیا۔',
    installing: 'نصب ہو رہا ہے۔ DuoWave دوبارہ شروع ہو گا اور چند سیکنڈ میں واپس آئے گا۔',
    trialTrying: (version, until) =>
        `ورژن ${version} کو اسپیکر کے RAM سے ${until} تک آزمایا جا رہا ہے۔ اگر یہ گر جائے تو اسپیکر خود بخود پچھلے پر واپس چلا جائے گا۔`,
    trialWaiting: (version) =>
        `ورژن ${version} نے آزمائش پاس کر لی اور پچھلے کی جگہ لے لی: جیسے ہی اسپیکر خاموش ہو گا، DuoWave چند سیکنڈ کے لیے دوبارہ شروع ہو گا۔`,
    trialStuck: (version, why) => `ورژن ${version} RAM سے چل رہا ہے مگر ابھی ڈسک پر لکھا نہیں گیا: ${why}`,
    trialAppsPaused: 'آزمائش کے لیے اسپیکر کی ایپس بند ہیں اور خود بخود دوبارہ چالو ہو جائیں گی۔',
    check: 'جانچیں',
    installingShort: 'نصب ہو رہا ہے…',
    updateWindowTitle: (version: string) => `${version} پر اپ ڈیٹ ہو رہا ہے`,
    updateWindowStarting: 'ڈاؤن لوڈ شروع ہو رہا ہے…',
    updateWindowDownloaded: (done: string, total: string) => `${total} میں سے ${done} MB ڈاؤن لوڈ ہو گئے`,
    updateWindowDownloadedSoFar: (done: string) => `${done} MB ڈاؤن لوڈ ہو گئے`,
    updateWindowInstalling: 'نیا ورژن نصب ہو رہا ہے…',
    updateWindowRestarting: 'DuoWave دوبارہ شروع ہو رہا ہے۔ پینل خود بخود واپس آ جائے گا۔',
    updateWindowKeepOn: 'کمپیوٹر اور DuoWave آن رکھیں۔ سب تیار ہونے پر ایپ خود بخود دوبارہ شروع ہو جائے گی۔',
    updateWindowHide: 'چھپائیں',
    updateWindowFailed: 'اپڈیٹ نصب نہیں ہوا',
    updateWindowRetry: 'دوبارہ کوشش کریں',
    updateWindowDone: (version: string) => `ہو گیا: ورژن ${version} نصب ہے`,
    update: 'اپڈیٹ کریں',
    updateBoth: (version) => `کمپیوٹر اور اسپیکر کو ${version} پر اپڈیٹ کریں`,
    installTextComputerFirst:
        'کمپیوٹر اسپیکر کو صرف اپنا ہی ورژن دیتا ہے، اور وہ اس سے پرانا ہے۔ پہلے اس کمپیوٹر کا DuoWave اپڈیٹ ہو گا — یہ دوبارہ شروع ہو گا اور ونڈو دوبارہ کھلے گی۔ پھر کمپیوٹر خود اسپیکر پر نیا ورژن نصب کرے گا: ترتیبات کی نقل لے گا، RAM سے آزما کر DuoWave دوبارہ شروع کرے گا۔ کچھ اور دبانے کی ضرورت نہیں۔',
    computerFirstStarted: (version) => `اس کمپیوٹر کا DuoWave اپڈیٹ ہو رہا ہے۔ جیسے ہی یہ ${version} چلائے گا، اسپیکر خود بخود اس کے پیچھے اپڈیٹ ہو جائے گا۔`,
    followsComputer: (version) => `اسپیکر کمپیوٹر کے بعد ${version} پر اپڈیٹ ہو گا — خود بخود، جیسے ہی کمپیوٹر نیا ورژن چلائے گا۔`,
    stationAhead: (station, computer) =>
        `اسپیکر پر DuoWave ${station} ہے، جو اس کمپیوٹر (${computer}) سے نیا ہے۔ کمپیوٹر کا DuoWave اپڈیٹ کریں۔`,
    computerFailed: (error) => `کمپیوٹر نے اسپیکر اپڈیٹ نہیں کیا: ${error}`,
    installTextOwn: 'اس کمپیوٹر کا DuoWave دوبارہ شروع ہو گا اور ونڈو دوبارہ کھلے گی۔',
    urgentByComputer: 'جو کمپیوٹر اسپیکر چلاتا ہے وہ اسے خود نصب کر لے گا جب کاننکشن ہو گا؛ آپ ابھی بھی کر سکتے ہیں۔',
    installAlone: 'کمپیوٹر کے بغیر نصب کریں',
    installAloneTitle: (version) => `${version} کو کمپیوٹر کے بغیر نصب کریں؟`,
    installAloneText:
        'عموماً اسپیکر کو وہی کمپیوٹر اپڈیٹ کرتا ہے جو اسے چلاتا ہے: وہ ترتیبات کی نقل لے کر اپنا ورژن نصب کرتا ہے۔ اس کے بغیر اسپیکر خود ریلیز سے نیا ورژن ڈاؤن لوڈ کرے گا، اس کی کلید جانچے گا اور RAM سے آزمائے گا — اگر یہ گر جائے تو اسپیکر پچھلے پر واپس چلا جائے گا۔ کمپیوٹر کے واپس آنے پر اس کا DuoWave بھی اپڈیٹ کریں۔',
};

export default ur;

// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const ur: PartialTranslation<typeof ru> = {
    attention: 'ایک نظر دہی',
    hearing: 'سماعت',
    whereHere: 'یہاں',
    whereHelper: 'مددگار',
    whereCloud: 'کلاؤڈ',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'آواز',
    and: 'اور',
    // The state on the right
    works: 'چل رہا ہے',
    broken: 'چل نہیں رہا',
    notChosen: 'منتخب نہیں',
    limit: 'حد',
    look: 'توجہ چاہیے',
    preparing: (percent: number | null) => (percent === null ? 'تیار ہو رہا ہے' : `تیار ہو رہا ہے، ${percent}%`),
    off: 'بند',
    starting: 'شروع ہو رہا ہے',
    downloading: (percent: number | null) => (percent === null ? 'ڈاؤن لوڈ ہو رہا ہے' : `ڈاؤن لوڈ ہو رہا ہے، ${percent}%`),
    stopping: 'روکا جا رہا ہے',
    failed: 'ناکام',
    paused: '«دوبارہ کوشش کریں» کا انتظار ہے',
    notHere: 'اس کمپیوٹر پر نہیں',
    // Hearing
    hearHere: 'اس کمپیوٹر پر بولی پہچانتا ہے',
    hearHereStation: 'اسپیکر خود بولی پہچانتا ہے',
    hearBy: (name: string) => `«${name}» بولی پہچانتا ہے`,
    hearCloud: (name: string) => (name ? `بولی کلاؤڈ میں پہچانی جاتی ہے، ${name}` : 'بولی کلاؤڈ میں پہچانی جاتی ہے'),
    hearYandex: 'اسپیکر کا کلاؤڈ بولی پہچانتا ہے',
    hearNone: 'ابھی کوئی بولی نہیں پہچانتا',
    // Model
    whereHearing: 'بولی کہاں پہچانی جاتی ہے',
    whereVoice: 'آواز کہاں سنائی دیتی ہے',
    whereModel: 'ماڈل کہاں سوچتا ہے',
    whereAbout: 'منتخب آلہ جب تک جڑا رہتا ہے چلتا رہتا ہے۔ جب وہ نہیں ہوتا تو گھر ترتیب سے اگلا لے لیتا ہے۔',
    whereHome: 'جیسا گھر فیصلہ کرے',
    whereHomeSub: '«آلات» میں Turbo کی ترتیب سے',
    whereNow: 'ابھی چل رہا ہے',
    whereAway: 'جڑا نہیں',
    modelAuto: (provider: string) => `${provider}، تیز اور سمجھدار ماڈل DuoWave خود چنتا ہے`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}، تیز ${fast}، سمجھدار ${smart}` : `${provider}، ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `تیز ${fastProvider} میں، سمجھدار ${smartProvider} میں`,
    modelEnv: (title: string, model: string) => `لانچ کی ترتیبات سے: ${title}، ${model}`,
    modelNone: 'ابھی کوئی ماڈل منتخب نہیں',
    // Voice
    speakHere: 'اس کمپیوٹر پر زبانی جواب دیتا ہے',
    speakHereStation: 'اسپیکر خود زبانی جواب دیتا ہے',
    speakBy: (name: string) => `«${name}» زبانی جواب دیتا ہے`,
    speakCloud: (name: string) => (name ? `آواز کلاؤڈ سے آتی ہے، ${name}` : 'آواز کلاؤڈ سے آتی ہے'),
    speakAlice: 'اسپیکر کی آواز میں جواب دیتا ہے',
    speakNone: 'ابھی کوئی زبانی جواب نہیں دیتا',
    // Agent
    agentBox: 'اس کمپیوٹر پر اپنی Linux مشین میں',
    agentElsewhere: 'اس کمپیوٹر کے لیے ابھی کوئی بلٹ اِن ایجنٹ نہیں ہے۔ آپ اپنا ایجنٹ «ایجنٹ» کے صفحے سے جوڑ سکتے ہیں۔',
    // Connections
    connectedNone: 'ابھی کچھ جڑا نہیں',
    connectedMore: (names: string, more: number) => `${names} اور ${more} مزید`,
    connectedCount: (n: number) => `${n} جڑے ہوئے`,
    connectedZero: 'کوئی نہیں',
    // Devices
    count: (n: number) => (['ایک', 'دو', 'تین', 'چار'][n - 1] ?? String(n)),
    hears: 'سنتا ہے',
    thinks: 'سوچتا ہے',
    speaks: 'بولتا ہے',
    thisComputer: 'یہ کمپیوٹر',
    offline: (n: number) => `جڑا نہیں: ${n}`,
    // This computer
    launchAtLogin: 'سائن ان پر شروع کریں',
    launchAtLoginSub: 'DuoWave کمپیوٹر کے ساتھ شروع ہوتا ہے اور پس منظر میں چلتا ہے۔',
    keepAwake: 'کمپیوٹر کو جگتا رکھیں',
    keepAwakeSub: 'آپ کے نہ ہونے پر ایجنٹ کام مکمل کر لیتا ہے۔ اسکرین بند ہو سکتی ہے۔',
};

export default ur;

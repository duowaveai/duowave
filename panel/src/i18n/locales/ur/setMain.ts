// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const ur: PartialTranslation<typeof ru> = {
    attention: 'ایک نظر دہی',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'چل نہیں رہا',
    notChosen: 'منتخب نہیں',
    limit: 'حد',
    look: 'توجہ چاہیے',
    preparing: (percent: number | null) => (percent === null ? 'تیار ہو رہا ہے' : `تیار ہو رہا ہے، ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'بولی کہاں پہچانی جاتی ہے',
    whereVoice: 'آواز کہاں سنائی دیتی ہے',
    whereModel: 'ماڈل کہاں سوچتا ہے',
    whereAbout: 'منتخب آلہ جب تک جڑا رہتا ہے چلتا رہتا ہے۔ جب وہ نہیں ہوتا تو گھر ترتیب سے اگلا لے لیتا ہے۔',
    whereHome: 'جیسا گھر فیصلہ کرے',
    whereHomeSub: '«آلات» میں Turbo کی ترتیب سے',
    whereNow: 'ابھی چل رہا ہے',
    whereAway: 'جڑا نہیں',
    // Voice
    // Agent
    // Connections
    nobody: 'کوئی نہیں',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'ماڈل DuoWave چنتا ہے',
    modelPair: (fast: string, smart: string) => `تیز ${fast}، سمجھدار ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'ابھی کچھ جڑا نہیں',
    connectedMore: (names: string, more: number) => `${names} اور ${more} مزید`,
    // Devices
    // This computer
    launchAtLogin: 'سائن ان پر شروع کریں',
    launchAtLoginSub: 'DuoWave کمپیوٹر کے ساتھ شروع ہوتا ہے اور پس منظر میں چلتا ہے۔',
    launchAtLoginSub__mac: 'DuoWave Mac کے ساتھ شروع ہوتا ہے اور پس منظر میں چلتا ہے۔',
    keepAwake: 'کمپیوٹر کو جگتا رکھیں',
    keepAwake__mac: 'Mac کو جگتا رکھیں',
    keepAwakeSub: 'آپ کے نہ ہونے پر ایجنٹ کام مکمل کر لیتا ہے۔ اسکرین بند ہو سکتی ہے۔',
};

export default ur;

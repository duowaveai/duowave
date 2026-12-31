// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const ur: PartialTranslation<typeof ru> = {
    backendMetal: 'Mac کے GPU پر',
    backendVulkan: 'GPU پر',
    backendCuda: 'NVIDIA GPU پر',
    backendRocm: 'AMD GPU پر',
    backendCpu: 'CPU پر',
    backendThis: 'اس کمپیوٹر پر',
    backendThis__mac: 'اس Mac پر',

    downloading: (done: number, total: number) => `ماڈل ڈاؤن لوڈ ہو رہا ہے · ${total} میں سے ${done} MB`,
    loadingWhile: (serving: string) => `نیا ماڈل لوڈ ہو رہا ہے، ${serving} کام کر رہا ہے`,
    loading: 'ماڈل لوڈ ہو رہا ہے…',
    readyHere: (where: string, device: string, fallback: string) => `یہاں چل رہا ہے، ${where}${device}${fallback} پر`,
    gpuFailed: '، GPU ناکام ہو گیا',
    failedServing: (serving: string) => `${serving} چل رہا ہے، اور نیا شروع نہیں ہوا`,
    failed: 'چل نہیں رہا',
    noModel: 'کوئی ماڈل منتخب نہیں',

    titleFailed: 'سننا شروع نہیں ہوا',
    titleSetup: 'سننے کی تیاری',
    downloadingNote: 'تقریر پہچان کا ماڈل ایک بار ڈاؤن لوڈ ہو رہا ہے۔ اس کے بعد یہ اسی کمپیوٹر پر، انٹرنیٹ کے بغیر چلے گا۔',
    downloadingNote__mac: 'تقریر پہچان کا ماڈل ایک بار ڈاؤن لوڈ ہو رہا ہے۔ اس کے بعد یہ اسی Mac پر، انٹرنیٹ کے بغیر چلے گا۔',
    progressLabel: 'پہچان کا ماڈل',
    notStarted: 'پہچان شروع نہیں ہوئی۔',
    listening: (serving: string) => `فی الحال ${serving} سن رہا ہے۔`,
    retrying: 'کوشش جاری ہے…',
    retry: 'دوبارہ کوشش کریں',
};

export default ur;

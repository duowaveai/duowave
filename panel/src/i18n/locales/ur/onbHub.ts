// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const ur: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'لیپ ٹاپ',
        weak: 'اپنے آپ پر ماڈلز کے لیے کمزور',
    },
    speaker: {
        alice: 'الیسا',
        callNote: 'اسپیکر پر ہر لفظ 8–14 MB RAM لیتا ہے۔',
    },
    mind: {
        why: {
            parakeet: '25 یورپی زبانیں سمجھتا ہے اور اِس کمپیوٹر پر تیز چلتا ہے',
            parakeet__mac: '25 یورپی زبانیں سمجھتا ہے اور اِس Mac پر تیز چلتا ہے',
            whisperTurbo: 'تقریباً ہر زبان سمجھتا ہے اور اِس کمپیوٹر پر اچھا چلتا ہے',
            whisperTurbo__mac: 'تقریباً ہر زبان سمجھتا ہے اور اِس Mac پر اچھا چلتا ہے',
            gigaam: 'روسی سب سے اچھی سمجھتا ہے اور RAM بچاتا ہے',
            whisperSmall: 'ہلکا: کمزور کمپیوٹر پر بوجھ نہیں ڈالتا',
            whisperSmall__mac: 'ہلکا: کمزور Mac پر بوجھ نہیں ڈالتا',
            piper: 'قدرتی لگتا ہے اور پروسیسر پر چلتا ہے',
            alba: 'اِس زبان کی ابھی اپنی آواز نہیں، انگریزی آواز بولتی ہے',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${total} میں سے ${done} MB`,
    },
    more: {
        phoneTitle: 'فون',
        phoneLead: 'فون سے پینل اور بات۔ کیمرہ کوڈ پر لیں۔',
        phoneQr: 'کوڈ دکھائیں',
        phoneNext: 'فون کے لیے کوڈ',
        speakerTitle: 'اسپیکر',
        speakerLead: 'Yandex Station کمرے میں سنتا اور جواب دیتا ہے۔',
        speakerMac: 'Mac مقامی نیٹ ورک کی اجازت مانگے گا: اسی طرح DuoWave اسپیکر ڈھونڈتا ہے۔',
        speakerRoot: 'اسپیکر میں root اور SSH ہونا چاہیے۔',
        speakerGuide: 'root کیسے ملیں',
        speakerOpen: 'اسپیکر ڈھونڈیں',
        speakerNext: 'اسپیکر کی تلاش',
        speakerDone: 'جوڑا گیا',
        turboLead: 'منی پی سی، Mac mini یا کوئی دوسرا کمپیوٹر بھاری کام سنبھالتا ہے: آواز، ماڈل اور ایجنٹ۔',
        turboOpen: 'Turbo شامل کریں',
        turboWait: 'اس کا 6 ہندسوں کا کوڈ یہاں دکھے گا۔ کمپیوٹر کے مانگنے کا انتظار ہے۔',
        turboJoined: (name: string) => (name ? `”${name}“ جڑ گیا` : 'Turbo جڑ گیا'),
        turboNext: 'دوسرا کمپیوٹر',
        wordDownloads: (size: string) => `${size} ڈاؤن لوڈ کرے گا`,
        deviceTitle: 'DuoWave کا آلہ',
        deviceLead: 'گول چابی، اسکرین کے ساتھ: اِس پر Deevi رہتا ہے، سنتا اور جواب دیتا ہے۔ اور گھڑیاں، ایئر بڈز اور ہر وہ چیز جس میں مائیکروفون ہو۔',
        soon: 'جلد',
        again: 'کھولیں',
        done: 'ہو گیا',
    },
    done: {
        dictationOff: 'آف',
        notChosen: 'نہیں چنا',
    },
};

export default ur;

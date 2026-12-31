// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'بولیں، اور متن وہیں آ جاتا ہے جہاں کرسر ہو۔',
    meetings: 'کال ریکارڈ کرتا ہے اور لکھتا ہے کہ کیا طے ہوا۔',
    touch: 'آپ کے کہنے پر اسکرین پر کلک اور ٹائپ کرتا ہے۔',
    needsAccess: 'اجازت چاہیے',
    unfit: 'اس کمپیوٹر کے لیے نہیں',
    unfit__mac: 'اس Mac کے لیے نہیں',
    recordings: (n: number): string => (n > 0 ? `ریکارڈنگز: ${n}` : 'ابھی کوئی ریکارڈنگ نہیں'),

    // What a feature hears with
    auto: 'خودکار',
    thisComputer: 'اس کمپیوٹر پر',
    thisComputer__mac: 'اس Mac پر',
    openPage: (page: string) => `”${page}“ کھولیں`,

    // Dictation
    moreDictation: 'زبان، بولی کی پہچان، مائیکروفون، ساؤنڈ، متن کا اندراج',
    hearing: 'سماعت',
    sound: 'ساؤنڈ',
    input: 'اندراج',

    // Meeting notes
    moreMeetings: 'کمپیوٹر کی آواز، زبان، مائیکروفون، نوٹس کی قسم',
    moreMeetings__mac: 'Mac کی آواز، زبان، مائیکروفون، نوٹس کی قسم',
    recent: 'حالیہ',
    all: (n: number) => `تمام ${n}`,
    fewer: 'کم دکھائیں',
    transcriptAndNotes: 'نقل اور نوٹس',

    // ScreenWave
    moreTouch: 'کون بلا سکتا ہے، فونز، ایپس کے لیے نوٹس',
    touchKey: 'اسے دبائیں اور بتائیں کہ کیا کرنا ہے۔',
    change: 'بدلیں',
    choose: 'چنیں',
    works: 'یہ کیسے کام کرتا ہے',
    touchHearing: 'سماعت',
    touchHearingSub: 'کمانڈز وہی سنتا ہے جو بات چیت میں آپ کو سنتا ہے۔',
    touchVoice: 'جواب کی آواز',
    touchVoiceSub: 'وہی جس میں Deevi جواب دیتا ہے۔',
};

export default words;

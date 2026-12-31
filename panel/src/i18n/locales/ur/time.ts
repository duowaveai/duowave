// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'گھر کا دن، خاموش اوقات کے ساتھ',
    night: 'خاموش',
    day: 'DuoWave پہلے بول سکتا ہے',
    dayAll: 'کوئی خاموش اوقات نہیں',
    fromChip: 'سے',
    toChip: 'تک',
    fromLabel: 'خاموش اوقات کا آغاز',
    toLabel: 'خاموش اوقات کا اختتام',
    now: (time: string) => `ابھی ${time}`,
    dnd: 'پریشان نہ کریں',
    dndOn: (at: string) => `${at} تک خاموشی: DuoWave، ایجنٹ اور ایپس صرف جواب دیتے ہیں۔ خبریں انتظار کریں گی۔`,
    dndOff: 'جب ابھی خاموشی چاہیے تو آن کریں۔ 12 گھنٹے بعد خود بند ہو جائے گا۔',
    quiet: 'خاموش اوقات',
    quietAbout: 'اس وقت DuoWave، ایجنٹ اور ایپس خود نہیں بولتے، صرف جواب دیتے ہیں۔ خبریں صبح تک انتظار کریں گی۔',
    quietOff: 'بند: DuoWave، ایجنٹ اور ایپس کسی بھی وقت بول سکتے ہیں۔',
    when: 'کب خاموشی ہو',
    until: 'تا',
    zone: 'ٹائم زون',
    zoneAbout: 'خاموش اوقات، شیڈول، رات کا کام اور جوابات میں وقت اسی کے مطابق چلتے ہیں۔',
    zoneOwn: 'اس کمپیوٹر کے مطابق',
    zoneOwn__mac: 'اس Mac کے مطابق',
    zoneOwnStation: 'اسپیکر کے مطابق',
    zoneNone: 'منتخب نہیں',
    zoneNoneAbout: 'اس کمپیوٹر نے اپنا ٹائم زون نہیں بتایا۔ وہ شہر یا ملک منتخب کریں جہاں آپ کا گھر ہے۔',
    zoneNoneAbout__mac: 'اس Mac نے اپنا ٹائم زون نہیں بتایا۔ وہ شہر یا ملک منتخب کریں جہاں آپ کا گھر ہے۔',
    zonePick: 'ٹائم زون منتخب کریں',
    zoneSearch: 'شہر یا ملک',
    zoneNotFound: 'کچھ نہیں ملا۔ کوئی ملک یا بڑا شہر آزمائیں۔',
    zoneMore: (n: number) => `پہلے ${n} دکھائے گئے ہیں۔ تلاش محدود کریں۔`,
    nightWork: 'رات کا کام',
    nightAbout: 'Deevi آپ کے سوتے وقت اپنا حافظہ اور سبق ترتیب دیتا ہے۔',
    schedule: 'شیڈول',
    toTime: 'خاموش اوقات اور شیڈول',
    toTimeSub: 'ایجنٹ کب خاموش رہتا ہے، اس کی نگرانیاں، یاد دہانیاں اور وقت پر کام',
};

export default words;

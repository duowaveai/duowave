// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const ur: PartialTranslation<typeof ru> = {
    reading: 'پڑھ رہا ہے…',
    // «How it learns»
    learnTitle: 'یہ کیسے سیکھتا ہے',
    learn: 'رات کو سیکھیں',
    learnAbout:
        'رات کو نیند ایونٹ لاگ میں دیکھتی ہے کہ آپ نے Sense یا گفتگو کی ونڈو کہاں درست کی، اور مثالیں اور تھریشولڈ کی تبدلیاں ڈھونڈتی ہے — سادہ اصولوں سے، بغیر ماڈل کے۔ رات ابھی شروع کی جا سکتی ہے: حافظہ → نیند۔',
    learnOff: 'بند: Sense کوڈ کے مطابق فیصلہ کرتا ہے۔',
    apply: 'خود نافذ کریں',
    applyAbout: 'جو رات کو ملتا ہے وہ فوراً استعمال ہوتا ہے، اور یہاں سے ہٹایا جا سکتا ہے۔ بند — ہر چیز “قبول کریں” کا انتظار کرتی ہے۔',
    onlySee: 'یہ صرف وہی بدل سکتا ہے جسے ترتیبات بدلنے کی اجازت ہو۔',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `فیصلے کا انتظار · ${n}`,
    waitingAbout: 'جب تک قبول نہ ہو، Sense اسے استعمال نہیں کرتا۔',
    accept: 'قبول کریں',
    reject: 'مسترد کریں',
    acceptAll: 'سب قبول کریں',
    rejectAll: 'سب مسترد کریں',
    // «In use»
    inUseTitle: 'استعمال میں',
    noneInUse: 'ابھی کچھ نہیں: Sense کوڈ کے مطابق فیصلہ کرتا ہے۔',
    remove: 'ہٹائیں',
    reset: 'پہلے جیسا کریں',
    resetTitle: 'پہلے جیسا کریں؟',
    resetText:
        'اس وقت استعمال ہونے والی تمام مثالیں اور تھریشولڈ کی تبدلیاں ہٹ جائیں گی، اور Sense دوبارہ کوڈ کے مطابق فیصلہ کرے گا۔ فیصلے کا انتظار کرنے والی چیزیں رہیں گی۔',
    resetOk: 'واپس کریں',
    // An example
    forSense: 'Sense',
    forWindow: 'گفتگو کی ونڈو',
    rights: {
        self: 'خود جواب دے',
        new: 'ایجنٹ کے لیے نیا کام',
        work: 'اس کام کے لیے جس کی بات ہو',
        take: 'گھر سے کہا: اسے لیں',
    },
    whys: {
        undone: 'کام فوراً روک دیا گیا',
        moved: 'الفاظ دوسرے کام میں منتقل کر دیے گئے',
        gave_away: 'فیس نے خود کام دے دیا',
        asked_agent: 'ایجنٹ سے کہا گیا',
        again: 'ویک ورڈ کے ساتھ دوبارہ کہا گیا',
    },
    // Thresholds
    thresholdsTitle: 'تھریشولڈز',
    thresholdsAbout:
        'ایک رات تھریشولڈ زیادہ سے زیادہ 0.05 بدلتی ہے، اور صرف اپنی پچھلی تبدلی کے بعد 20 فیصلوں کے بعد: اس کے اوپر کی غلط چوئیں اسے بڑھاتی ہیں، اُس سے تھوڑا نیچے درست کی گئی “خود” جوابیں اسے گھٹاتی ہیں۔',
    keys: {
        agent: 'ایجنٹ کو دیں',
        small: (lang: string) => `چھوٹا ماڈل · ${lang}`,
        seat: (lang: string) => `Sense سیٹ · ${lang}`,
    },
    keyAbout: {
        agent: 'Sense کو کتنا یقین ہونا چاہیے تاکہ وہ خود کام ایجنٹ کو دے۔',
        small: 'چھوٹے ماڈل کو کتنا یقین ہونا چاہیے تاکہ اس کا جواب مان لیا جائے۔',
        seat: 'Sense سیٹ کے ماڈل کو کتنا یقین ہونا چاہیے تاکہ اس کا جواب مان لیا جائے۔',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · کوڈ میں ${code}` : `${now}، جیسا کوڈ میں ہے`),
    bounds: (min: string, max: string) => `${min} سے ${max} تک`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `تھریشولڈ سے اوپر غلط: ${wrong}، نیچے درست: ${missed}، فیصلے: ${decisions}`,
    removeMove: (then: string) => `ہٹائیں — واپس ${then}`,
    // «Last 7 days»
    weekTitle: 'پچھلے 7 دن',
    weekAbout: 'ایونٹ لاگ سے۔',
    picks: 'الفاظ کہاں گئے',
    by: {
        sense: 'Sense',
        face: 'فیس',
        reader: 'فریس پڑھنا',
        rules: 'اصول',
    },
    decisions: 'Sense کے فیصلے',
    corrections: 'اصلاحات',
    moved: 'الفاظ منتقل ہوئے',
    receipts: 'بغیر ثبوت “ہو گیا” کہا',
    offers: 'ایجنٹ کو دینے کی پیشکش کی',
    offersLine: (yes: number, no: number, late: number) => `ہاں ${yes} · نہیں ${no} · دیر سے ${late}`,
    window: 'گفتگو کی ونڈو',
    windowLine: (taken: number, dropped: number, missed: number) => `لیا ${taken} · نہیں لیا ${dropped} · غلط ${missed}`,
};

export default ur;

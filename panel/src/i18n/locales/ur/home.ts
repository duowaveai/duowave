// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const words: PartialTranslation<typeof ru> = {
    modeRelay: 'اسپیکر',
    modeGateway: 'اسپیکر + آپ کا AI',
    modeOwn: 'آپ کا AI',
    modeUnavailable: 'یہ موڈ یہاں ابھی آن نہیں کیا جا سکتا۔',
    modeGroup: 'کون جواب دیتا ہے',
    switching: 'بدل رہا ہوں — اسپیکر چند سیکنڈ میں دوبارہ جڑ جائے گا…',
    reconnecting: 'اسپیکر نئے موڈ میں دوبارہ جڑ رہا ہے…',
    collapse: 'چھپائیں',
    more: 'مزید',
    adminSwitches: ' یہ ایڈمن بدلتا ہے۔',
    yandexEar: 'اسپیکر کا کلاؤڈ سماعت',
    yandexEarNote: 'اپنی سماعت کے بغیر سوال اسپیکر کا کلاؤڈ پہچانتا ہے اور آپ کا AI جواب دیتا ہے۔ اس کے لیے آواز اسپیکر کے کلاؤڈ جاتی ہے۔',
    autoNow: (mode, reason, since, from) => `ابھن ”${mode}“: ${reason} منذ ${since}۔ جب ”${from}“ واپس آئے گا تو میں اس پر لوٹ جاؤں گا۔`,
    stayIn: (mode) => `”${mode}“ میں رہیں`,
    warnTitle: 'اسپیکر کی آواز چنی گئی ہے — اسپیکر کے کلاؤڈ کے بغیر نہیں بجے گی',
    warnText: '”آپ کا AI“ موڈ میں اس کی جگہ ہماری آواز بولے گی (یا اگر اپنا آواز سرور نہ ہو تو اسپیکر خاموش رہے گا)۔ اپنی آواز چنیں — یا ایسے ہی آگے بڑھیں۔',
    pickOwnVoice: 'اپنی آواز چنیں',
    proceed: 'جاری رکھیں',
    cancel: 'منسوخ کریں',
    whoAnswered: 'کس نے کتنا جواب دیا',
    relayObserves: '”اسپیکر“ موڈ: اسپیکر جواب دیتا ہے، DuoWave صرف دیکھتا ہے۔',
    warmingUp: 'DuoWave تیار ہو رہا ہے — یہ ایک سیکنڈ میں آ جائے گا۔',
    legendOwn: 'اپنا',
    legendYandex: 'اسپیکر',
    legendOff: 'بند',
    capabilities: (n) => `${n} ${plural(n, { one: 'صلاحیت', other: 'صلاحیتیں' })}`,
    sayToStation: 'اسپیکر سے کچھ کہیں — یہاں معلوم ہوگا کہ کس نے جواب دیا۔',
    servedSince: (own, yandex) => `شروع سے نمٹا گیا: ہمارے — ${own} · اسپیکر کے — ${yandex}`,
    couldNot: (n) => ` · نہ نمٹا سکے — ${n}`,
    recentRequests: 'حالیہ درخواستیں',
    conversationHistory: 'بات چیت کی سرگزشت',
    notYet: 'ابھی دستیاب نہیں',
    allCount: (n) => `سب ${n}`,
    quoted: (text) => `”${text}“`,
};

export default words;

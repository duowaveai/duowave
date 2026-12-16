// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const ur: PartialTranslation<typeof ru> = {
    modelsTitle: 'ماڈل اور ایجنٹ',
    modelsSub: 'ChatGPT، DeepSeek…',
    serviceTitle: 'کلاؤڈ سروس',
    alice: 'اسپیکر',
    columnTitle: 'اسپیکر',
    columnSub: 'سنتا اور بولتا ہے',
    computerTitle: 'کمپیوٹر',
    pcOffSub: 'بند کیا جا سکتا ہے',
    pcHelpsSub: 'مدد کر رہا ہے',
    homeSubPc: 'آپ کے نیٹ ورک پر اسپیکر اور کمپیوٹر',
    captionPc: 'سننا اور آواز گھر میں، کمپیوٹر پر کام کرتی ہے۔ باہر صرف درخواست کا متن جاتا ہے، ماڈل اور کلاؤڈ سروس کی طرف۔',
    homeSubStation: 'صرف اسپیکر، کمپیوٹر کے بغیر',
    captionStation: 'ہب خود اسپیکر پر چلتا ہے۔ آپ کی پسند سے اسپیکر یا کلاؤڈ سنتا اور بولتا ہے، اور کلاؤڈ کا ماڈل سوچتا ہے۔',
    homeSubTogether: 'اسپیکر اور کمپیوٹر مل کر',
    captionTogether: 'جب تک کمپیوٹر چالو ہے، یہ بولی پہچانتا اور جواب بولتا ہے۔ جب یہ بند ہو، یہ کام کلاؤڈ یا اسپیکر کرتا ہے، تو اسپیکر کبھی خاموش نہیں ہوتا۔',
    capEar: 'سننا',
    capVoice: 'آواز',
    capConn: 'کنکشن',
    silent: 'آواز کے جانے کی جگہ نہیں: ہب کمپیوٹر پر چل رہا ہے اور کمپیوٹر سو رہا ہے۔',
    mapLabel: (text: string) => `خاکہ: آواز کہاں جاتی ہے۔ ${text}`,
    zoneHome: 'گھر',
    zoneCloud: 'کلاؤڈ',
    zoneCloudSub: 'انٹرنیٹ کے ذریعے',
    legendHome: 'گھر میں ہی رہتا ہے',
    legendNet: 'انٹرنیٹ کے ذریعے',
    legendGateway: 'ہب',
    legendSettings: 'ترتیبات',
    hears: 'سنتا ہے',
    thinks: 'سوچتا ہے',
    speaks: 'بولتا ہے',
};

export default ur;

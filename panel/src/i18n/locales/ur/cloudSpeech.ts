// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const ur: PartialTranslation<typeof ru> = {
    hearingTitle: 'کلاؤڈ سننا',
    voiceTitle: 'کلاؤڈ آواز',
    hearingWindow: 'کلاؤڈ میں سننا',
    voiceWindow: 'کلاؤڈ میں آواز',
    hearingAbout: 'انٹرنیٹ پر ایک سروس بولی پہچانتی ہے، کمپیوٹر کے ماڈلز اور اسپیکر کے کلاؤڈ کے بغیر۔ ہر جملہ وہاں الگ درخواست کے طور پر جاتا ہے۔',
    voiceAbout: 'انٹرنیٹ پر ایک سروس جوابات بولتی ہے، کمپیوٹر کے ماڈلز اور اسپیکر کے کلاؤڈ کے بغیر۔',
    service: 'سروس',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'اپنا پتہ',
    off: 'بند',
    model: 'ماڈل',
    voice: 'آواز',
    url: 'سروس کا پتہ',
    urlHint: 'https://… /v1، OpenAI سے موافق',
    keyOf: (service: string) => `${service} کلید`,
    keyShared: (service: string) => `${service} کلید پہلے سے موجود ہے: وہی جو ماڈل کی ہے۔`,
    keySharedNote: 'یہ کلید ماڈل کے ساتھ مشترک ہے: نئی کلید وہاں بھی اسے بدل دے گی۔',
    keyOwn: 'کلید محفوظ ہو گئی۔',
    keyOptional: 'کلید، اگر سروس مانگے',
    newKey: 'نئی کلید',
    save: 'محفوظ کریں',
    check: 'جانچیں',
    works: 'چل رہا ہے۔',
    ready: 'چل رہا ہے',
    notReady: 'سیٹ نہیں ہے',
    fromEnv: 'DuoWave کی .env میں سیٹ ہے۔ پینل سے چلانے کے لیے یہاں محفوظ کریں۔',
    keyKept: 'کلید DuoWave کے خزانے میں رکھی جاتی ہے۔',
    adminOnly: 'صرف ایڈمن سیٹ کر سکتا ہے۔',
    whereKey: 'کلید کہاں سے ملیں',
    saved: 'محفوظ ہو گیا۔ اگلے جملے سے چلے گا۔',
};

export default ur;

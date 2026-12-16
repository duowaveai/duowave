// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const ur: PartialTranslation<typeof ru> = {
    title: 'کلاؤڈ آوازیں',
    forApps: 'ایپس کے لیے',
    intro: 'ایپس اپنی باتیں کمپیوٹر کی آوازوں سے بولتی ہیں، اور کلید کے ساتھ کلاؤڈ آوازوں سے بھی۔ باتوں کا متن فراہم کرنے والے کو جاتا ہے اور آپ کا پلان خرچ کرتا ہے، اس لیے ہر ایپ پہلے آپ کا «ہاں» پوچھتی ہے۔',
    keySet: (hint: string) => `کلید …${hint}`,
    noKey: 'کلید نہیں',
    cloud: 'کلاؤڈ',
    paid: 'پیسے',
    connected: 'کنکشن ہو گیا',
    check: 'چیک کریں',
    works: (voices: number) => `چل رہا ہے۔ آوازیں: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${limit} میں سے ${left} ${unit} باقی${tier ? `، پلان ${tier}` : ''}`,
    newKey: 'نئی کلید',
    keyOf: (title: string) => `${title} کی کلید`,
    save: 'محفوظ کریں',
    removeKey: 'کلید ہٹائیں',
    whereKey: 'کلید کہاں سے ملیں',
    keyByPeople: 'کنکشن کے حق والا شخص کلید پیسٹ کرتا ہے۔',
    removeTitle: (title: string) => `${title} کی کلید ہٹائیں؟`,
    removeText: 'ایپس اس کی آوازوں سے بولنا بند کر دیں گی۔',
    remove: 'ہٹائیں',
    removed: 'کلید ہٹا دی گئی۔',
};

export default ur;

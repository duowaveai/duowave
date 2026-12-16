// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const ur: PartialTranslation<typeof ru> = {
    title: 'ابھی',
    view: 'کیسے دکھائیں',
    desk: 'ڈیسک',
    list: 'فہرست',
    loading: 'دیکھ رہا ہوں کہ کیا ہو رہا ہے…',
    unavailable: '«ابھی» کی فیڈ لوڈ نہیں ہوئی۔',
    nothing: 'ابھی کچھ ہو نہیں رہا اور آپ کا کچھ انتظار نہیں۔',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} کام آپ کا انتظار کر رہے ہیں، ${going} جاری ہیں۔`
            : going > 0
              ? `${going} کام جاری ہیں۔`
              : 'ابھی کچھ ہو نہیں رہا۔',
    all: 'پوری فہرست',
    hintsLead: 'مثلاً کہیں:',
    toolsHint: 'اپنے اے آئی ٹولز جوڑیں اور ان کے کام یہاں نظر آئیں گے۔ یہ ایپس میں ہے، کنکشنز ٹیب پر۔',
    toolsOpen: 'جوڑیں',
};

export default ur;

// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const ur: PartialTranslation<typeof ru> = {
    appCrashedLog: 'ونڈو: ایپ کریش ہو گئی',
    appCrashed: 'ایپ کی ونڈو کریش ہو گئی:',
    moduleNotHere: 'یہ ماڈیول اس ہب کا نہیں ہے',
    noPlugin: 'ماڈیول کوئی پلگ ان نہیں دیتا: export default definePlugin({…})',
    noPart: (part: string) => `ایپ میں «${part}» نہیں ہے`,
    failed: 'کام نہیں بنا',
    noTask: 'کوئی ٹاسک نہیں',
    midiTooBig: 'فائل 256 KB سے بڑی ہے — یہ سادہ دھن نہیں ہے۔',
    probeSilent: (id: string) => `ایپ ${id} کی ونڈو نے جواب نہیں دیا`,
    frameTitle: (id: string) => `ایپ ${id} کی ونڈو`,
    reloadedItself: 'ونڈو خود ہی دوبارہ لوڈ ہو گئی — بند کر دی گئی',
    notAFile: 'فائل نہیں ہے',
    asks: (id: string, title: string) => `«${id}» پوچھتا ہے: ${title}`,
    didNotOpen: 'ونڈو نہیں کھلی:',
    tileFailed: 'نہیں کھلا',
};

export default ur;

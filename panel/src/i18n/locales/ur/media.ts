// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const ur: PartialTranslation<typeof ru> = {
    viewerLabel: 'دیکھیں',
    close: 'بند کریں',
    previous: 'واپس',
    next: 'اگلا',
    counter: (n: number, of: number) => `${n} از ${of}`,
    fullscreen: 'پوری اسکرین',
    share: 'شیئر کریں',
    original: 'اصل فائل ڈاؤن لوڈ کریں',
    opening: 'کھل رہا ہے…',
    notShown: 'براؤزر یہ فائل نہیں دکھاتا، لیکن آپ اسے ڈاؤن لوڈ کر سکتے ہیں۔',
    notPlayed: 'براؤزر یہ فائل نہیں چلاتا، لیکن آپ اسے ڈاؤن لوڈ کر سکتے ہیں۔',
    failed: 'کھل نہ سکا',
    noViewer: 'پینل کا ویور یہاں نہیں ہے',
    nothing: 'دکھانے کے لیے کچھ نہیں',
    ownPath: 'اپنے فولڈر کی کسی فائل کا راستہ چاہیے، مثلاً episodes/01.mp4',
    draftNoFolder: 'ڈرافٹ کا اپنا فولڈر نہیں ہے',
    model3d: '3D ماڈل',
    model3dHint: 'انگلی یا ماؤس سے گھمائیں، دو انگلیوں یا ویل سے زوم کریں',
    model3dLoading: 'ماڈل لوڈ ہو رہا ہے…',
    model3dFailed: 'ماڈل نہیں کھلا',
    model3dTooBig: 'ماڈل 20 MB سے بڑا ہے: یہاں اسے نہیں گھمایا جا سکتا',
    model3dNoGl: 'یہاں 3D نہیں بنایا جاتا',
    model3dFile: 'یہ پرنٹنگ یا کسی اور 3D پروگرام کی فائل ہے: آپ اسے ڈاؤن لوڈ کر سکتے ہیں۔',
};

export default ur;

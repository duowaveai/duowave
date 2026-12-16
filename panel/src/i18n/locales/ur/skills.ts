// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const ur: PartialTranslation<typeof ru> = {
    tabsLabel: 'ایپ کے حصے',
    tabMine: 'میری ایپس',
    tabConnections: 'کنکشنز',
    fromApps: 'ایپس سے',
    back: 'ایپس',
    workshop: 'ورکشاپ',
    contributedFailed: (title: string, plugin: string) =>
        `”${title}“ نہیں کھلا: ایپ ”${plugin}“ میں خرابی ہے (تفصیل براؤزر کونسول میں)۔ باقی ایپس کام کر رہی ہیں۔`,
    placeFromApp: 'ایپ سے',
    unsupportedTitle: 'ابھی دستیاب نہیں',
    teach: 'سکھائیں',
};

export default ur;

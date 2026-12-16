// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/skills.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/skills';

const bn: PartialTranslation<typeof ru> = {
    tabsLabel: 'অ্যাপের বিভাগসমূহ',
    tabMine: 'আমার',
    tabConnections: 'সংযোগসমূহ',
    fromApps: 'অ্যাপ থেকে',
    back: 'অ্যাপ',
    workshop: 'ওয়ার্কশপ',
    contributedFailed: (title: string, plugin: string) =>
        `“${title}” খুলল না — “${plugin}” অ্যাপে একটি ত্রুটি আছে (বিস্তারিত ব্রাউজার কনসোলে)। অন্য অ্যাপগুলি ঠিক আছে।`,
    placeFromApp: 'অ্যাপ থেকে',
    unsupportedTitle: 'এখনও সমর্থিত নয়',
    teach: 'শেখান',
};

export default bn;

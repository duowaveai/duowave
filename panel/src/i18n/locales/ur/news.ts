// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const ur: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'اسپیکر کی خبریں',
    opmlTitleOwn: 'DuoWave کی خبریں',
    noNewFeeds: 'فائل میں کوئی نئی فیڈ نہیں ہے۔',
    title: 'خبریں',
    checkBusy: 'فیڈز کھل رہی ہیں…',
    check: 'فیڈز چیک کریں',
    aboutSpeaker:
        '“کیا نئی ہے؟” کہیں، اور اسپیکر ان فیڈز کی سرخیاں پڑھے گا اور ماڈل انہیں دہرائے گا۔ “کھیل کی خبریں” اور کیٹلاگ کے دیگر موضوعات اپنے موضوع کی فیڈز لیتی ہیں۔ فیڈز کے بغیر اسپیکر خود خبریں سناتا ہے۔',
    aboutOwn:
        '“کیا نئی ہے؟” کہیں، اور DuoWave ان فیڈز کی سرخیاں پڑھے گا اور ماڈل انہیں دہرائے گا۔ “کھیل کی خبریں” اور کیٹلاگ کے دیگر موضوعات اپنے موضوع کی فیڈز لیتی ہیں۔ فیڈز کے بغیر کوئی خبریں نہیں۔',
    yourFeeds: 'آپ کی فیڈز',
    yourFeedsAside: (on: number, all: number) => `${all} میں سے ${on} آن`,
    noFeeds: 'ابھی کوئی نہیں: نیچے کیٹلاگ سے شامل کریں یا اپنا پتہ دے کر۔',
    feedLabel: (name: string) => `فیڈ ${name}`,
    remove: 'ہٹائیں',
    catalog: 'کیٹلاگ',
    topics: 'کیٹلاگ کے موضوعات',
    readingCatalog: 'کیٹلاگ پڑھا جا رہا ہے…',
    added: 'شامل ہو گئی',
    add: 'شامل کریں',
    catalogNote: 'کیٹلاگ کھلی فہرستوں (awesome-rss-feeds، Wikidata) اور اشاعتیں کی اپنی فیڈز سے بنایا گیا ہے۔ ہر فیڈ گھر سے چیک کی گئی ہے۔',
    ownFeed: 'آپ کی اپنی فیڈ',
    addressLabel: 'RSS یا Atom فیڈ کا پتہ',
    addressPlaceholder: 'RSS یا Atom کا پتہ: https://…',
    look: 'دیکیں',
    headlines: (count: number, first: string) => `اس میں اب ${count} سرخیاں ہیں۔ پہلی سرخیاں: ${first}`,
    topicLabel: 'فیڈ کا موضوع',
    noTopic: 'کوئی موضوع نہیں',
    alreadyHave: 'پہلے سے موجود ہے',
    opmlTitle: 'کسی اور ریڈر سے',
    opmlNote: 'کسی اور ریڈر سے فیڈز OPML فائل کے ذریعے لائیں، یا اپنی فیڈز اس کے لیے محفوظ کریں۔',
    opmlReading: 'پڑھا جا رہا ہے…',
    opmlImport: 'OPML فائل کھولیں',
    opmlExport: 'OPML فائل محفوظ کریں',
};

export default ur;

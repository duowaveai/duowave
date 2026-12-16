// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const bn: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'স্পিকারের খবর',
    opmlTitleOwn: 'DuoWave-এর খবর',
    noNewFeeds: 'ফাইলে কোনো নতুন ফিড নেই।',
    title: 'খবর',
    checkBusy: 'ফিড খোলা হচ্ছে…',
    check: 'ফিড দেখুন',
    aboutSpeaker:
        'বলুন “কী নতুন?”, আর স্পিকার এই ফিডগুলোর শিরোনাম পড়ে শোনাবে, মডেল সেগুলো বর্ণনা করবে। “খেলার খবর”-সহ ক্যাটালগের অন্য বিষয়গুলো নিজের বিষয়ের ফিড নেয়। ফিড না থাকলে স্পিকার নিজেই খবর বলে।',
    aboutOwn:
        'বলুন “কী নতুন?”, আর DuoWave এই ফিডগুলোর শিরোনাম পড়ে শোনাবে, মডেল সেগুলো বর্ণনা করবে। “খেলার খবর”-সহ ক্যাটালগের অন্য বিষয়গুলো নিজের বিষয়ের ফিড নেয়। ফিড না থাকলে কোনো খবর নেই।',
    yourFeeds: 'আপনার ফিড',
    yourFeedsAside: (on: number, all: number) => `${all}-এর মধ্যে ${on} চালু`,
    noFeeds: 'এখনো কিছু নেই: নিচের ক্যাটালগ থেকে বা নিজের ঠিকানা দিয়ে একটি যোগ করুন।',
    feedLabel: (name: string) => `ফিড ${name}`,
    remove: 'সরান',
    catalog: 'ক্যাটালগ',
    topics: 'ক্যাটালগের বিষয়',
    readingCatalog: 'ক্যাটালগ পড়া হচ্ছে…',
    added: 'যোগ হয়েছে',
    add: 'যোগ করুন',
    catalogNote: 'ক্যাটালগ তৈরি হয়েছে খোলা তালিকা (awesome-rss-feeds, Wikidata) আর প্রকাশনাগুলোর নিজেদের ফিড থেকে। প্রতিটি ফিড বাড়ি থেকে যাচাই করা হয়েছে।',
    ownFeed: 'আপনার নিজের ফিড',
    addressLabel: 'RSS বা Atom ফিডের ঠিকানা',
    addressPlaceholder: 'RSS বা Atom ঠিকানা: https://…',
    look: 'দেখুন',
    headlines: (count: number, first: string) => `এখন এতে ${count}টি শিরোনাম আছে। প্রথমগুলো: ${first}`,
    topicLabel: 'ফিডের বিষয়',
    noTopic: 'কোনো বিষয় নেই',
    alreadyHave: 'আগে থেকেই আছে',
    opmlTitle: 'অন্য রিডার থেকে',
    opmlNote: 'OPML ফাইল দিয়ে অন্য রিডার থেকে ফিড আনুন, বা সেটির জন্য আপনার ফিড সেভ করুন।',
    opmlReading: 'পড়া হচ্ছে…',
    opmlImport: 'একটি OPML ফাইল খুলুন',
    opmlExport: 'একটি OPML ফাইল সেভ করুন',
};

export default bn;

// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const bn: PartialTranslation<typeof ru> = {
    whoAnswers: 'কে উত্তর দেয়',
    pillOwn: 'নিজের',
    pillOwnYandex: 'নিজের + স্পিকার',
    pillYandex: 'স্পিকার',
    pillYandexOwn: 'স্পিকার + নিজের',
    pillOff: 'বন্ধ',
    noteOwn: 'শুধু আমাদের কোড উত্তর দেয়',
    noteOwnYandex: 'আগে আমাদের, অচেনা কথা স্পিকার সামলায়',
    noteYandex: 'পুরোটা স্পিকারের হাতে',
    noteOff: 'কেউ নয়: অনুরোধ “এখনো সমর্থিত নয়”-এ চলে যায়',
    musicOwn: 'শুধু আপনার “গান” ফোল্ডার আর গানের অ্যাপ',
    musicOwnYandex: 'আগে আপনার “গান” ফোল্ডার, সেখানে না থাকলে স্পিকার চালায়',
    musicFolder: '“গান” ফোল্ডার',
    musicEmpty: 'এখনও খালি। এখানে আপনার গান রাখুন',
    musicAlso: {
        mac: (name: string) => `“${name}” Mac-এর “গান” ফোল্ডারও বাজে`,
        computer: (name: string) => `“${name}” কম্পিউটারের “গান” ফোল্ডারও বাজে`,
    },
    waitingGateway: 'হাবের জন্য অপেক্ষা করা হচ্ছে…',
    search: 'খুঁজুন',
    searchLabel: 'স্কিলগুলোতে খুঁজুন',
    changeSuffix: ', বদলান',
    served: (mine: number, yandex: number) => `আমাদের দিকে ${mine}, স্পিকারে ${yandex}`,
    noRequests: 'এখনো কোনো অনুরোধ নেই',
    noOwnImplementation: 'নিজের বাস্তবায়ন নেই',
    nothingFound: 'কিছু পাওয়া যায়নি।',
    relayNote: 'মোড এখন “স্পিকার”: এটি কার্যকর হবে “স্পিকার + আপনার AI” এবং “আপনার AI”-তে। ',
    ownNote: 'মোড এখন “আপনার AI”: “স্পিকার” ধাপগুলো বাদ যায়, আর “স্পিকার + আপনার AI”-তে সেগুলো আগের মতোই কাজ করে। ',
    mayEditNote: 'কে উত্তর দেবে তা বেছে নিতে একটি সারিতে ট্যাপ করুন। পছন্দটি সঙ্গে সঙ্গে কার্যকর হয়, রিস্টার্ট ছাড়াই। ',
    adminOnlyNote: 'কে উত্তর দেবে তা শুধু মালিক বেছে নিতে পারেন। ',
    envDefault: 'নতুন ডেটাবেসের জন্য .env-এর ROUTES-ই ডিফল্ট থাকে।',
    envChanged: ' এখন প্যানেলের পরিবর্তনগুলো কার্যকর আছে। ',
    envIsDefault: ' এখন ডিফল্ট কার্যকর আছে। ',
    count: (n: number) => `${n} ${plural(n, { one: 'স্কিল', other: 'স্কিল' })}.`,
    sheetLabel: (title: string) => `কে উত্তর দেয়: ${title}`,
    close: 'বন্ধ করুন',
    withoutYandexInOwn: '“আপনার AI”-তে স্পিকার উত্তর দেয় না।',
    willBecome: (to: string, from: string) => `“${from}”-এর বদলে “${to}” হবে`,
    applying: 'প্রয়োগ করা হচ্ছে…',
    apply: 'প্রয়োগ করুন',
    cancel: 'বাতিল করুন',
    adminOnly: 'কে উত্তর দেবে তা শুধু মালিক বেছে নিতে পারেন।',
};

export default bn;

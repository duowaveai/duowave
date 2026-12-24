// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'আরও',
    moreCount: (n: number) => `আরও ${n}টি`,
    moreApps: 'আরও অ্যাপ',
    fold: 'কম দেখান',
    pageComes: 'অ্যাপ লোড হচ্ছে',
    pageAway: 'হাব উত্তর দিচ্ছে না। হাব ফিরে এলে পেজটি খুলবে।',
    title: 'মেনুর অ্যাপ',
    setup: 'বাঁ দিকে ও নিচে কী দেখাবে',
    tune: 'কাস্টমাইজ করুন',
    side: 'বাঁ দিকে',
    dock: 'নিচে',
    inSide: (app: string) => `${app}, বাঁ দিকে`,
    inDock: (app: string) => `${app}, নিচে`,
    drag: 'সাজাতে টেনে সরান',
    move: (app: string) => `${app}: উপর ও নিচের তীর দিয়ে সরান`,
    moved: (app: string, at: number, of: number) => `${app}: ${of}টির মধ্যে ${at} নম্বরে`,
    under: '“আরও”-এর মধ্যে',
    sideNote: 'ছয়টির বেশি অ্যাপ হলে প্রথম পাঁচটি দেখা যায়, বাকিগুলো খুললে দেখা যায়।',
    dockNote: (n: number) => `এই স্ক্রিনের নিচে ${n}টি অ্যাপ ধরে। এর বেশি বেছে নিলে শেষ বোতামটি “আরও” হয়ে যায়।`,
    dockEverywhere: 'কম্পিউটারে চারটি আর ফোনে দুটি অ্যাপ ধরে। বাকিগুলো “আরও”-এর মধ্যে যায়।',
    appsCome: 'অ্যাপগুলো লোড হচ্ছে',
    away: 'হাব উত্তর দিচ্ছে না। হাব ফিরে এলে মেনু সাজাতে পারবেন।',
    none: 'যেসব অ্যাপের নিজের পেজ আছে, সেগুলো এখানে দেখা যাবে।',
    newApps: 'নতুন অ্যাপ',
    after: 'ইনস্টলের পর অ্যাপ রাখুন',
    afterAbout: 'শুধু যেসব অ্যাপের নিজের পেজ আছে',
    afterAsks: 'অ্যাপ যেখানে চায়',
    afterSide: 'বাঁ দিকে',
    afterNone: 'কোথাও নয়',
    where: 'কোথায় দেখাবে',
    whereSide: 'বাঁ দিকের তালিকায়',
    whereDock: 'নিচে',
    whole: 'মেনুর সব অ্যাপ',
    news: (n: number) => `${n}টি নতুন`,
    hasNews: 'নতুন কিছু আছে',
    showNews: 'সংখ্যা দেখান',
    showNewsAbout: 'অ্যাপে নতুন কতগুলো আছে',
    newsOf: (app: string) => `${app}, নতুন জিনিসের সংখ্যা`,
};

export default words;

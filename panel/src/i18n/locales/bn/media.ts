// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const bn: PartialTranslation<typeof ru> = {
    viewerLabel: 'ভিউয়ার',
    close: 'বন্ধ করুন',
    previous: 'পিছনে',
    next: 'পরবর্তী',
    counter: (n: number, of: number) => `${of}-এর মধ্যে ${n}`,
    fullscreen: 'পুরো স্ক্রিন',
    share: 'শেয়ার করুন',
    original: 'মূল ফাইল ডাউনলোড করুন',
    opening: 'খোলা হচ্ছে…',
    notShown: 'ব্রাউজার এই ফাইল দেখাতে পারে না, তবে আপনি এটি ডাউনলোড করতে পারেন।',
    notPlayed: 'ব্রাউজার এই ফাইল চালাতে পারে না, তবে আপনি এটি ডাউনলোড করতে পারেন।',
    failed: 'খোলা যায়নি',
    noViewer: 'প্যানেলের ভিউয়ার এখানে নেই',
    nothing: 'দেখানোর কিছু নেই',
    ownPath: 'নিজের ফোল্ডারের ফাইলের পথ দরকার, যেমন episodes/01.mp4',
    draftNoFolder: 'খসড়ার নিজের কোনো ফোল্ডার নেই',
    model3d: '3D মডেল',
    model3dHint: 'আঙুল বা মাউস দিয়ে ঘোরান, দুই আঙুল বা হুইল দিয়ে জুম করুন',
    model3dLoading: 'মডেল লোড হচ্ছে…',
    model3dFailed: 'মডেল খোলা যায়নি',
    model3dTooBig: 'মডেল 20 MB-এর বেশি: এখানে এটি ঘোরানো যায় না',
    model3dNoGl: 'এখানে 3D আঁকা হয় না',
    model3dFile: 'এটি প্রিন্ট বা অন্য 3D প্রোগ্রামের ফাইল: আপনি এটি ডাউনলোড করতে পারেন।',
};

export default bn;

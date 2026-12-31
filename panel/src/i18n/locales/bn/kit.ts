// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'একটি' : n} ${plural(n, { one: 'কাজ', other: 'কাজ' })}`;

const bn: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} আপনার জন্য অপেক্ষা করছে`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'একটি' : running) : things(running)} চলছে`);
        return parts.length ? `${name}. ${parts.join(', ')}. দ্রুত সেটিংস` : `${name}. দ্রুত সেটিংস`;
    },
    waitingWord: (n: number) => 'আপনার জন্য অপেক্ষা করছে',
    runningWords: (n: number) => `${n} কাজ চলছে`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'আরও',
    foldChanged: (n: number) => `বদলানো হয়েছে: ${n}`,
    backTo: (label: string) => `ফিরে যান: ${label}`,
    close: 'বন্ধ করুন',
    more: 'আরও',
    page: {
        title: 'কিট',
        lead: 'প্রতিটি অংশ «এক DuoWave ইন্টারফেস» ক্যানভাসের বোর্ড থেকে আঁকা। সেগুলোর সাথে মিলিয়ে দেখুন.',
        buttons: 'বাটন',
        dark: 'সংরক্ষণ করুন',
        plain: 'বাতিল করুন',
        outline: 'ঠিক করুন',
        danger: 'সংযোগ বিচ্ছিন্ন করুন',
        busy: 'সংরক্ষণ হচ্ছে',
        switches: 'সুইচ ও নির্বাচন',
        rows: 'সারি',
        rowTitle: 'শোনা',
        rowSub: 'এই কম্পিউটারে কথা চিনতে পারে',
        rowSub__mac: 'এই Mac-এ কথা চিনতে পারে',
        works: 'কাজ করছে',
        toggleTitle: 'কম্পিউটার জাগ্রত রাখুন',
        toggleSub: 'আপনি না থাকলেও এজেন্ট তার কাজ শেষ করে. স্ক্রিন বন্ধ হতে পারে.',
        fields: 'ফিল্ড',
        fieldLabel: 'মেসেজ স্বাক্ষর',
        search: 'একটি সংযোগ খুঁজুন',
        cards: 'কার্ড',
        cardTitle: 'Linux 6.18 সম্পর্কে খবর',
        cardSub: 'এজেন্ট সূত্রগুলো পড়ছে: ৪ of ৬',
        stop: 'থামান',
        progress: 'পড়া সূত্র',
        board: 'প্রজেক্ট বোর্ড',
        boardPlan: [
            { text: 'সকালের সরাসরি ফ্লাইট খুঁজুন', state: 'done' as const },
            { text: 'সমুদ্রের ধারে একটি শান্ত হোটেল', state: 'working' as const },
            { text: 'প্রথম সন্ধ্যার জন্য একটি টেবিল', state: 'pending' as const },
            { text: 'বুক করে টাকা দিন', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'লেনা',
        windows: 'উইন্ডো',
        openWindow: 'একটি উইন্ডো খুলুন',
        openConfirm: 'জিজ্ঞাসা করুন',
        windowTitle: 'Telegram',
        windowAbout: 'সংযুক্ত',
        innerTitle: 'কোথায় লিখবেন',
        innerOpen: 'উইন্ডো থেকে উইন্ডো খুলুন',
        confirmTitle: 'Telegram বিচ্ছিন্ন করবেন?',
        confirmText: 'DuoWave আর আপনাকে লিখবে না এবং সেখান থেকে কাজ নেবে না. যেকোনো সময় আবার সংযুক্ত করতে পারবেন.',
        chips: ['স্বাভাবিক', 'ছোট করে', 'আরও বিস্তারিত', 'মজা করে', 'কড়া'],
        segments: ['ডেস্ক', 'তালিকা', 'ক্যাটালগ'],
        filters: ['সব', 'ডেস্কে', 'আপনার বানানো'],
        chip: 'উইজেট',
    },
};

export default bn;

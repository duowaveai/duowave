// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const bn: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'আমন্ত্রণ কোড আছে?',
    dwInviteLabel: 'আমন্ত্রণ কোড',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'প্রয়োগ করুন',
    dwInviteWhy: 'সাইন ইন করার আগে এটি দিন: আমন্ত্রণের উপহার শুধু সাইটে আপনার একদম প্রথম সাইন ইনেই দেওয়া হয়।',
    dwNoCode: 'কোড ছাড়া কানেক্ট করুন',

    keyUnknown: 'এই কী দেখে সার্ভিস বুঝতে পারলাম না। “সেটিংস” → “চিন্তা”-এ গিয়ে যোগ করুন, সেখানে নিজেই সার্ভিস বেছে নিতে পারবেন।',
    keyUnknownNote: 'এই কী দেখে সার্ভিস বুঝতে পারলাম না। তার ঠিকানা লিখুন — OpenAI-সামঞ্জস্যপূর্ণ যেকোনোটি চলবে।',
    keyUrlLabel: 'সার্ভিসের ঠিকানা',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'মডেল',
    keyModelPlaceholder: 'মডেল — সার্ভিস নিজে না বললে',
    keyNeedsUrl: 'সার্ভিসের ঠিকানা লিখুন: এটি https:// দিয়ে শুরু হয়।',

    localAgain: 'আবার পরীক্ষা করুন',
    localFoundNote: (model: string) => `${model} উত্তর দেয়, প্রশ্ন কখনো বাড়ির বাইরে যায় না। আমরা আপনার জন্য বেছেছি; বদলাতে “সেটিংস” → “চিন্তা”-এ যান।`,
    localFoundBackup: (model: string, title: string) =>
        `${model} উত্তর দেয়। এই কম্পিউটারের মডেল নীরব থাকলে প্রশ্ন ইন্টারনেটের মাধ্যমে ব্যাকআপ “${title}”-এ যায়। বদলাতে “সেটিংস” → “চিন্তা”-এ যান।`,
    localFoundSmart: (model: string, title: string) =>
        `${model} উত্তর দেয়; কঠিন প্রশ্ন ইন্টারনেটের মাধ্যমে “${title}”-এ যায়। বদলাতে “সেটিংস” → “চিন্তা”-এ যান।`,
    noBackup: 'ব্যাকআপ ছাড়া',

    step: {
        waitTitle: (name: string) => `${name}-এর পাতায় আপনার জন্য অপেক্ষা করছি`,
        waitNote: 'ব্রাউজারে পাতাটি খুলে দিয়েছি। সাইন ইন করুন এবং “Allow” চাপুন। এখানে সব নিজেই হবে।',
        openAgain: 'আবার খুলুন',
        manual: 'নিজেই ফিরে এল না?',
        inviteSet: 'আমন্ত্রণ কোড দেওয়া আছে। উপহার সাইন ইনের সাথে আসবে।',
        thinks: (model: string) => `${model} চিন্তা করে`,
        connect: 'কানেক্ট করুন',
        hearingList: 'কী দিয়ে শোনা হবে',
        hearCloud: 'ইন্টারনেটের মাধ্যমে',
        keyOfService: (names: string) => (names ? `একটি সার্ভিসের কী দরকার: ${names}।` : 'একটি সার্ভিসের কী দরকার।'),
        serviceKey: 'সার্ভিসের কী',
        keyUnknown: 'এই কী দেখে বোঝা যায় না এটি কার। সেটিংসে “কথাবার্তা” পাতায় সার্ভিসটি যুক্ত করুন।',
        voiceList: 'কোন ভয়েস উত্তর দেবে',
        voiceDownload: 'বেছে নিলে ডাউনলোড হবে',
        voicesMore: 'আরও ভয়েস ও আপনার নিজের ভয়েস সেটিংসে আছে।',
        voiceDuowaveHead: 'সাবস্ক্রিপশনে DuoWave',
        voiceCloudHead: 'ইন্টারনেটের মাধ্যমে',
        voiceBy: (service: string) => `${service}, ইন্টারনেট দিয়ে`,
        voiceCloud: 'ইন্টারনেটের একটি ভয়েস',
    },
};

export default bn;

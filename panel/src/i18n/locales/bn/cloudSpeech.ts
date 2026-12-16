// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const bn: PartialTranslation<typeof ru> = {
    hearingTitle: 'ক্লাউড শ্রবণ',
    voiceTitle: 'ক্লাউড ভয়েস',
    hearingWindow: 'ক্লাউডে শ্রবণ',
    voiceWindow: 'ক্লাউডে ভয়েস',
    hearingAbout: 'ইন্টারনেটের একটি সার্ভিস কথা চেনে, কম্পিউটারের মডেল ছাড়া আর স্পিকারের ক্লাউড ছাড়া। প্রতিটি বাক্য আলাদা অনুরোধ হিসেবে সেখানে যায়।',
    voiceAbout: 'ইন্টারনেটের একটি সার্ভিস উত্তরগুলো বলে ওঠে, কম্পিউটারের মডেল ছাড়া আর স্পিকারের ক্লাউড ছাড়া।',
    service: 'সার্ভিস',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'নিজের ঠিকানা',
    off: 'বন্ধ',
    model: 'মডেল',
    voice: 'ভয়েস',
    url: 'সার্ভিসের ঠিকানা',
    urlHint: 'https://… /v1, OpenAI-সঙ্গত',
    keyOf: (service: string) => `${service}-এর কী`,
    keyShared: (service: string) => `${service}-এর কী আগে থেকেই আছে: মডেলেরটাই একই।`,
    keySharedNote: 'এই কী মডেলের সাথে শেয়ার করা: নতুন কী সেখানেও বদলে দেবে।',
    keyOwn: 'কী সংরক্ষিত হয়েছে।',
    keyOptional: 'কী, যদি সার্ভিস চায়',
    newKey: 'নতুন কী',
    save: 'সংরক্ষণ করুন',
    check: 'পরীক্ষা করুন',
    works: 'কাজ করছে।',
    ready: 'কাজ করছে',
    notReady: 'সেট আপ হয়নি',
    fromEnv: 'DuoWave-এর .env-এ দেওয়া আছে। প্যানেল থেকে নিয়ন্ত্রণ করতে এখানে সংরক্ষণ করুন।',
    keyKept: 'কী DuoWave-এর ভল্টে রাখা আছে।',
    adminOnly: 'শুধু অ্যাডমিন সেট আপ করতে পারেন।',
    whereKey: 'কী কোথায় পাবেন',
    saved: 'সংরক্ষিত হয়েছে। পরের বাক্য থেকে কাজ করবে।',
};

export default bn;

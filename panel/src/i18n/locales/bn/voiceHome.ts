// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const bn: PartialTranslation<typeof ru> = {
    pageVoice: 'ভয়েস',
    pageVoiceSub: 'কে বলে, মডেল, আপনার নিজের ভয়েস',
    pageHearing: 'শোনা',
    pageHearingSub: 'কী দিয়ে শোনা হয়, মডেল, শব্দ',

    waitTitle: 'ভয়েস অপেক্ষা করছে',
    waitPill: (name: string) => `${name} আপনার সিদ্ধান্তের জন্য অপেক্ষা করছে`,
    waitPillFailed: (name: string) => `${name}: ভয়েস চালু হয়নি`,
    waitPillModel: (name: string, model: string) => `${name}: ${model} ইনস্টল হচ্ছে`,
    waitPillAnyModel: (name: string) => `${name}: ভয়েস মডেল ইনস্টল হচ্ছে`,
    waitPillBackup: (name: string) => `${name}: ব্যাকআপ ভয়েস ইনস্টল হচ্ছে`,
    backupCant: (name: string) => `${name}-এর ভয়েস এই কম্পিউটারে চলবে না।`,
    backupCant__mac: (name: string) => `${name}-এর ভয়েস এই Mac-এ চলবে না।`,
    backupInstall: (name: string, voice: string) => `ব্যাকআপ ভয়েস ${voice} ইনস্টল হচ্ছে। এখানে ${name} এই ভয়েসে কথা বলবে।`,
    backupChip: (name: string) => `${name} · ব্যাকআপ ভয়েস`,
    waitPillFile: (name: string) => `${name}: ভয়েস ডাউনলোড হচ্ছে`,
    waitPillImprint: (name: string) => `${name}: ভয়েস নেওয়া হচ্ছে`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'একটি ভয়েস আপনার সিদ্ধান্তের জন্য অপেক্ষা করছে',
    waitOn: (computer: string) => `“${computer}”-এ`,
    waitMeanwhile: 'আপনি উত্তর না দেওয়া পর্যন্ত আগের ভয়েসই বলে।',
    waitLater: 'পরে সিদ্ধান্ত নেব',
    waitAdminOnly: 'মালিকই উত্তর দিতে পারেন।',

    modelTitle: (name: string) => `“${name}”-এর ভয়েস মডেল`,
    modelSub: (computer: string) => `“${computer}”-এ শোনা যায়`,
    modelNow: (engine: string, state: string) => `এখন ${engine}, ${state}`,
    modelApply: (engine: string) => `${engine}-এ যান`,
    modelApplied: 'পছন্দ সেভ হয়েছে: মডেল কম্পিউটারে ইনস্টল হবে, আর ভয়েস নিজে থেকেই বদলাবে।',
    modelAway: 'ভয়েস-ওয়ালা কম্পিউটার অফলাইনে আছে। এটি ফিরলে আপনি মডেল বেছে নিতে পারবেন।',
    modelNone: 'কম্পিউটারে এমন কোনো মডেল নেই যাতে এই ভয়েস চলবে, তাই ব্যাকআপ ভয়েস বলছে।',
    modelNoRoom: (list: string, free: string) => `ডিস্কে ধরে না: ${list}। ${free} GB খালি আছে।`,
    ownHereOnly: 'নিজের ভয়েস Turbo কম্পিউটারে রেকর্ড হয়। সেখানে DuoWave খুলুন: “সেটিংস” → “Deevi”।',

    ownRowSub: 'আপনার রেকর্ডিং থেকে তৈরি ভয়েস',
    ownCount: (n: number) => `নেওয়া ভয়েস: ${n}`,
    ownCreate: 'নিজের ভয়েস তৈরি করুন',

    computerVoices: 'কম্পিউটারের ভয়েস',
    computerHearing: 'কম্পিউটারের শোনা',

    wordTitle: 'ওয়েক ওয়ার্ড',
    wordsTitle: 'শব্দ',
    wordIs: (word: string) => `“${word}”-এ সাড়া দেয়।`,
    wordDefault: (word: string) => `“${word}”-এ সাড়া দেয়, ডিফল্ট হিসেবে।`,
    wordAbout: 'নিজের শব্দ আসে চরিত্রের সাথে। এখনো কোনো শব্দ নেই, ক্যাটালগে খুঁজে পেতে পারেন।',
    wordAboutMany: 'এটি একটাই শব্দ শোনে: অন্যটি চালু করলে আগেরটি বন্ধ হয়ে যায়। বন্ধ শব্দ স্পিকারের মেমোরি নেয় না।',
    wordAliceOnly: (word: string) => `শুধু “${word}”`,
    wordListening: 'শুনছে',
    wordOff: 'বন্ধ',
    wordTurnOn: 'চালু করুন',
    wordTurnOff: 'বন্ধ করুন',
    wordFind: 'শব্দ খুঁজুন',
    wordRemoveAll: 'সব শব্দ সরান',
    wordRemoveAllTitle: 'সব শব্দ সরাবেন?',
    wordRemoveAllText: 'স্পিকার থেকে শব্দগুলো মুছে যাবে, মেমোরি আর স্টোরেজ খালি হবে। স্পিকার তার নিজের শব্দে সাড়া দেবে। ক্যাটালগ থেকে শব্দ ফেরানো যাবে।',
    wordOpen: 'চরিত্র বেছে নিন',

    briefTitle: 'ভয়েস ও শোনা',
    briefVoice: 'ভয়েস',
    briefHearing: 'শোনা',
    briefVoiceAbout: 'কে বলে, মডেল, আপনার নিজের ভয়েস',
    briefHearingAbout: 'শনাক্তকরণের মডেল',

    onbOwnTitle: 'বা আপনার নিজের ভয়েস',
    onbOwnAbout: 'স্পিকার আপনার ভয়েসে উত্তর দিতে পারে: এক মিনিটের টেক্সট জোরে পড়ুন, ভয়েস এক মিনিটেই তৈরি।',
    onbOwnCreate: 'নিজের ভয়েস তৈরি করুন',
    onbOwnOn: 'হয়ে গেছে: স্পিকার আপনার ভয়েসে কথা বলে।',
    onbOwnStationMissed: (problem: string) => `ভয়েস তৈরি, কিন্তু স্পিকার সেটিতে বদলায়নি: ${problem}। “সেটিংস” → “Deevi”-তে বদলে নিন।`,
};

export default bn;

// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const bn: PartialTranslation<typeof ru> = {
    title: 'AI-কে জিজ্ঞেস করুন',
    aboutStation: 'স্পিকারের মতোই মডেল ও টুল, শুধু স্পিকার ছাড়া।',
    aboutComputer: 'ভয়েসের মতোই কথোপকথন, শুধু লেখা আকারে এবং সব সংযুক্ত সার্ভারসহ।',
    metaModel: 'মডেল',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP টুল: ${tools}`,
    unreachable: 'DuoWave উত্তর দিচ্ছে না। আবার চেষ্টা করুন।',
    questionLabel: 'প্রশ্ন',
    placeholder: 'যেমন: আজ Todoist-এ আমাদের কী আছে?',
    ask: 'জিজ্ঞেস করুন',
    restart: 'আবার শুরু করুন',
    introStation:
        'স্পিকারকে যা জিজ্ঞেস করতেন তা-ই জিজ্ঞেস করুন: মডেল কথায় উত্তর দেবে এবং প্রয়োজনে সংযুক্ত সার্ভারের টুল ডাকবে। স্পিকারের নিজের কমান্ড এখানে চলে না।',
    introComputer:
        'ভয়েসে যা জিজ্ঞেস করতেন তা-ই জিজ্ঞেস করুন: মডেল কথায় উত্তর দেবে এবং প্রয়োজনে সংযুক্ত সার্ভারের টুল ডাকবে। এটি “বলুন” বোতামের মতোই কথোপকথন।',
    firstWord: (seconds: string) => `প্রথম শব্দ ${seconds} সেকেন্ডে`,
    outsideText: 'ইন্টারনেট থেকে লেখা',
    waitingServer: 'সার্ভারের উত্তরের জন্য অপেক্ষা করছি',

    sheet: {
        allow: 'অনুমতি দিন',
        decline: 'প্রত্যাখ্যান করুন',
        open: 'খুলুন',
        keep: 'Documents-এ সংরক্ষণ করুন',
        details: 'বিস্তারিত',
        fewer: 'বিস্তারিত লুকান',
        always: 'সবসময় অনুমতি আছে',
        alwaysNote: 'এমন ধাপ আর জিজ্ঞেস করবে না।',
        savedHere: 'এই কম্পিউটারে সংরক্ষিত',
        savedHere__mac: 'এই Mac-এ সংরক্ষিত',
        allowed: 'অনুমতি দেওয়া হয়েছে',
        declined: 'প্রত্যাখ্যাত',
        failed: 'কাজ হয়নি',
        noAnswer: 'কোনো উত্তর আসেনি',
        later: 'এখন নয়',
        putOff: 'পিছিয়ে দেওয়া হয়েছে',
        unfold: (head: string) => `খুলুন: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'এর অনুমতি বাড়িতে, DuoWave উইন্ডোতে দেওয়া যায়।',
        tapOnly: 'শুধু ট্যাপে',
        working: 'উত্তর পাঠানো হচ্ছে…',
    },
};

export default bn;

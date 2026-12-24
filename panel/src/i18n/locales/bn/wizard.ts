// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const bn: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `${name} ইনস্টল করুন`,
    lead: 'যা যা দরকার সব আমি ইনস্টল করব এবং কখন ডাকতে পারবেন বলে দেব।',
    what: 'কী কী ইনস্টল হবে',
    rights: 'একসঙ্গে অনুমতি দিন',
    cancel: 'এখন নয়',
    start: 'সব ইনস্টল করুন',
    close: 'বন্ধ করুন',
    hide: 'লুকান',
    retry: 'আবার চেষ্টা করুন',
    open: 'খুলুন',
    later: 'অ্যাপের কার্ড থেকে চালিয়ে যান — উইজার্ড দেখাবে কোথায় থেমেছিল।',
    resume: 'ইনস্টল চালিয়ে যান',

    sizeMb: (mb: number) => `${mb} মেগাবাইট`,

    stepCharacter: (name: string) => `${name} বাড়িতে উত্তর দেবে`,
    stepVoice: 'কম্পিউটারের ভয়েস',
    stepApp: (name: string) => `${name} চালু হচ্ছে`,


    sayWord: (word: string) => `বলুন: “${word}, কেমন আছো?”`,
    sayPhrase: (word: string, phrase: string) => `বলুন: “${word}, ${phrase}”`,
    vpnPhrase: 'VPN চালু করো',
    readyApp: (name: string) => `হয়ে গেছে: ${name} চলছে`,
    settling: (name: string) => `${name} এখনো সেট হচ্ছে`,
    settlingModel: (name: string, percent: number) => `${name} সেট হচ্ছে · মডেল ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} সেট হচ্ছে · ভয়েস ${percent} %`,
    settlingStalled: (name: string) => `${name} সেট হচ্ছে · ডাউনলোড আটকে আছে — আবার চেষ্টা করছি`,
    settlingAway: (name: string) => `${name} সেট হচ্ছে · কম্পিউটারের জন্য অপেক্ষা`,
    settlingFailed: (name: string) => `${name}: ভয়েস ইনস্টল হয়নি`,
    settlingTitle: (name: string) => `${name} সেট হচ্ছে`,
    settlingAbout: 'ক্যারেক্টার আর তার ওয়েক ওয়ার্ড জায়গায় আছে। ভয়েস কম্পিউটারে ইনস্টল হচ্ছে — ততক্ষণে পুরোনো ভয়েস উত্তর দেয়, নতুনটা নিজেই চালু হবে।',
    settlingModelRow: 'ভয়েস মডেল',
    settlingModelWait: 'ডাউনলোডের প্রস্তুতি চলছে',
    settlingModelDone: 'ইনস্টল হয়েছে',
    settlingAwayLong: 'কম্পিউটার অফলাইনে আছে — ফিরলেই চালিয়ে যাবে',
    settlingVoiceRow: 'ক্যারেক্টারের ভয়েস',
    settlingVoiceOn: 'চালু হচ্ছে',
    settlingVoiceLater: 'মডেলের পরে',
    settlingDrop: 'দেখা বন্ধ করুন',
    settlingNothingToRetry: 'আবার চেষ্টার কিছু নেই: ভয়েস আর মডেলের জন্য অপেক্ষা করছে না।',
    pillWaits: (name: string) => `${name} — স্পিকারের জন্য অপেক্ষা`,
    pillPreparing: (name: string) => `${name} — স্পিকারে প্রস্তুত হচ্ছে`,
    pillBlocked: (name: string) => `${name}: স্পিকার নিজের সেট ডাউনলোড করতে পারছে না`,
    blockedTitle: (name: string) => `${name} এখনো ইনস্টল হয়নি`,
    blockedText: (why: string) => `স্পিকার এই ক্যারেক্টারের সেট ডাউনলোড করতে পারছে না। আমি প্রতি দুই মিনিটে আবার চেষ্টা করছি। কারণ: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'ফিড সাড়া দিচ্ছে না',
    blockedDrop: 'ইনস্টল করবেন না',
    blockedKeep: 'অপেক্ষা করুন',
    pillGoing: (name: string, percent: number) => `${name} ইনস্টল হচ্ছে, ${percent}%`,
    pillMany: (count: number, percent: number) => `${count}${plural(count, { one: 'টি অ্যাপ', other: 'টি অ্যাপ' })} ইনস্টল হচ্ছে, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `হয়ে গেছে: ${name}`,
    engineSection: 'ভয়েস মডেল',
    engineOnReady: (engine: string) => `${engine}-এর ভয়েস — আগেই ইনস্টল আছে`,
    engineOther: 'অন্যটা বেছে নিন',
    engineReady: 'কম্পিউটারে আগেই আছে',
    engineLoading: (percent: number) => `ডাউনলোড হচ্ছে · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `${gb} গিগাবাইট ডাউনলোড হবে · RAM প্রায় ${ram} গিগাবাইট`,
    engineWay: { snapshot: 'এর জন্য ভয়েস প্রস্তুত আছে', reference: 'স্যাম্পল থেকে ভয়েস তৈরি করে', none: '' },
    engineNoRoom: (need: string, free: string) => `ধরবে না: দরকার ${need} গিগাবাইট, খালি ${free} গিগাবাইট`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `কম্পিউটারে ${free} গিগাবাইট খালি: ${names.join(' এবং ')} ধরবে না। ${fit} ${size ? `ধরবে — ${size} গিগাবাইট` : 'আগেই ইনস্টল আছে'}।`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `কম্পিউটারে ${free} গিগাবাইট খালি আছে। সবচেয়ে ছোট মডেল, ${smallest}-এর দরকার ${need} গিগাবাইট। আরও ${more} গিগাবাইট খালি করুন।`,
    ramShort: (need: string, free: string) => `RAM টানাটানি: ভয়েসের দরকার প্রায় ${need} গিগাবাইট, খালি ${free} গিগাবাইট — আটকে যেতে পারে।`,
    turboAway: (computer: string) => `“${computer}” কম্পিউটার অফলাইনে আছে — জাগলেই ভয়েস ইনস্টল হবে। আপনার পছন্দ রাখা থাকবে।`,
    stepModel: (engine: string, computer: string) => `“${computer}”-এ ${engine} মডেল`,
    stepVoiceOn: (name: string, computer: string) => `“${computer}”-এ ${name}-এর ভয়েস`,
    doneTitle: 'হয়ে গেছে',
    alice: 'স্পিকার',
};

export default bn;

// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'একসাথে সব ডিভাইসে কার্যকর',
    asleep: { mac: 'Mac জেগে উঠলে কার্যকর হবে', computer: 'কম্পিউটার জেগে উঠলে কার্যকর হবে' },
    screens: 'আপনার সব স্ক্রিনে কার্যকর',
    each: 'প্রতিটি ডিভাইসে আলাদা',
    own: {
        mac: 'শুধু এই Mac-এ কার্যকর',
        computer: 'শুধু এই কম্পিউটারে কার্যকর',
        speaker: 'শুধু এই স্পিকারে কার্যকর',
        phone: 'শুধু এই ফোনে কার্যকর',
        browser: 'শুধু এই ব্রাউজারে কার্যকর',
    },
    far: {
        mac: 'শুধু ওই Mac-এই বদলানো যায়',
        computer: 'শুধু ওই কম্পিউটারেই বদলানো যায়',
        phone: 'শুধু ওই ফোনেই বদলানো যায়',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'কী বদলাবে',
    when: 'কখন',
    who: 'কে বদলাতে পারেন',
    kept: 'কোথায় রাখা থাকে',
    whatOnly: (name: string) => `শুধু ${name}`,
    whatBrowser: 'শুধু এই ব্রাউজার',
    whatScreens: 'আপনার সব স্ক্রিন। বাড়ির অন্যদেরটা আলাদা',
    whatEach: 'যে ডিভাইসের পাতা আপনি খুলবেন',
    whenOnce: 'সঙ্গে সঙ্গে',
    whenAwake: 'সঙ্গে সঙ্গে। ডিভাইস ঘুমিয়ে থাকলে, জেগে ওঠার পরে',
    whenWakes: { mac: 'Mac জেগে উঠলে। তার আগে পর্যন্ত হাব আপনার পছন্দ মনে রাখবে', computer: 'কম্পিউটার জেগে উঠলে। তার আগে পর্যন্ত হাব আপনার পছন্দ মনে রাখবে' },
    whoOwner: 'মালিক, যেকোনো ডিভাইস থেকে',
    whoYou: 'আপনি, যেকোনো ডিভাইস থেকে',
    whoHere: {
        mac: 'আপনি, ওই Mac থেকেই',
        computer: 'আপনি, ওই কম্পিউটার থেকেই',
        phone: 'আপনি, ওই ফোন থেকেই',
        browser: 'আপনি, ওই ব্রাউজার থেকেই',
    },
    whoEach: 'নিজের কম্পিউটার ও ফোনে আপনি, স্পিকারে মালিক',
    keptHub: 'হাবে',
    keptHubOn: (name: string) => `হাবে, এখন সেটি ${name}`,
    keptHere: {
        mac: 'এই Mac-এ',
        computer: 'এই কম্পিউটারে',
        phone: 'এই ফোনে',
        browser: 'এই ব্রাউজারে',
    },
    keptFar: {
        mac: 'ওই Mac-এই',
        computer: 'ওই কম্পিউটারেই',
        phone: 'ওই ফোনেই',
    },
    keptEach: 'ডিভাইসেই, স্পিকারের বেলায় হাবে',

    // The list of the settings
    groupAll: 'সব ডিভাইসে একই',
    groupDevices: 'ডিভাইস',
    add: 'যোগ করুন',
    // The search: an app that keeps settings of its own
    apps: 'অ্যাপ',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'হাব',
    lines: {
        here: {
            mac: 'এই Mac',
            computer: 'এই কম্পিউটার',
            speaker: 'এই স্পিকার',
            phone: 'এই ফোন',
        },
        hereHub: { mac: 'এই Mac, হাব', computer: 'এই কম্পিউটার, হাব' },
        hereHelps: { mac: 'এই Mac, হাবকে সাহায্য করে', computer: 'এই কম্পিউটার, হাবকে সাহায্য করে' },
        farHub: 'হাব, সেটিংস রাখে',
        farHelps: 'Turbo, হাবকে সাহায্য করে',
        farPhone: 'চ্যাট, ভয়েস ও সেটিংস',
        hears: 'শোনে ও উত্তর দেয়',
        relay: 'যেকোনো নেটওয়ার্ক থেকে প্যানেল খোলে',
    },
    // The dot of a device that sleeps or does not answer
    away: 'অফলাইন',
    online: 'অনলাইন',
};

export default words;

// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const bn: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'কীবোর্ড',

    // midi.ts
    noBrowserMidi: 'এই উইন্ডোতে ব্রাউজার MIDI নেই (DuoWave অ্যাপ, Safari): কীবোর্ড নিজেই শোনে কম্পিউটার।',
    httpNoMidi: 'বাড়ির ঠিকানায় (http) ব্রাউজার পেজকে MIDI দেয় না: কীবোর্ডযুক্ত কম্পিউটারে প্যানেল খুলুন।',
    exampleKeyboard: 'উদাহরণ: স্ক্রিনের কীবোর্ড। আপনার নিজের কীবোর্ড “হ্যাঁ”-এর পরে যুক্ত হবে।',
    gatewayNoKeyboardBrowser: 'হাবে কোনো কীবোর্ড নেই। কীবোর্ড কি এই ডিভাইসে? ব্রাউজার দিয়ে যুক্ত করুন।',
    gatewayNoKeyboard: 'হাবে কোনো কীবোর্ড নেই।',
    plugKeyboardBrowser: 'DuoWave চলা কম্পিউটারে কীবোর্ড লাগান (USB)। কীবোর্ড কি এই ডিভাইসে? ব্রাউজার দিয়ে যুক্ত করুন।',
    plugKeyboard: 'DuoWave চলা কম্পিউটারে কীবোর্ড লাগান (USB)।',
    midiDenied: 'ব্রাউজার MIDI অনুমতি দেয়নি: অনুমতি সাইটের সেটিংসে (অ্যাড্রেস বারের তালার আইকন)।',
    browserNoKeyboard: 'ব্রাউজার কীবোর্ড দেখতে পাচ্ছে না: এটি এই ডিভাইসে লাগান।',
    midiTooBig: 'ফাইল ২৫৬ KB-এর বেশি — এটি কোনো সাধারণ সুর নয়।',

    // index.tsx
    fnFailed: (fn: string) => `${fn} চলেনি`,
    appOffOnStation: (title: string) => `স্পিকারে “${title}” অ্যাপ বন্ধ আছে।`,
};

export default bn;

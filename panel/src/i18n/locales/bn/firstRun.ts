// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const bn: PartialTranslation<typeof ru> = {
    title: (name: string) => `“${name}” স্পিকারে ইতিমধ্যে DuoWave চলছে`,
    about: 'কম্পিউটার ঘুমিয়ে থাকলেও স্পিকার নিজে উত্তর দেয়। চালু থাকলে এই কম্পিউটার তাকে সাহায্য করতে পারে: কথা চিনতে পারা, উত্তর বলা, ভারী কাজ নেওয়া, সেটিংসের ব্যাকআপ রাখা। পরে DuoWave-কে কম্পিউটারে আনতে পারবেন: “সেটিংস” → স্পিকারের পাতা → “অন্য হাব বেছে নিন”।',
    about__mac: 'Mac ঘুমিয়ে থাকলেও স্পিকার নিজে উত্তর দেয়। চালু থাকলে এই Mac তাকে সাহায্য করতে পারে: কথা চিনতে পারা, উত্তর বলা, ভারী কাজ নেওয়া, সেটিংসের ব্যাকআপ রাখা। পরে DuoWave-কে Mac-এ আনতে পারবেন: “সেটিংস” → স্পিকারের পাতা → “অন্য হাব বেছে নিন”।',
    help: 'স্পিকারের Turbo হিসেবে কম্পিউটার',
    help__mac: 'স্পিকারের Turbo হিসেবে Mac',
    moreStations: (names: string) => `DuoWave আছে এমন আরও স্পিকার: ${names}।`,
};

export default bn;

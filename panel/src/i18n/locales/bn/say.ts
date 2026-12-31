// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const bn: PartialTranslation<typeof ru> = {
    title: 'বলুন',
    stationOnline: 'স্পিকার অনলাইনে',
    stationOffline: 'স্পিকার অফলাইনে',
    placeholder: 'কী বলবে?',
    inputLabel: 'যে টেক্সট বলবে',
    sendLabel: 'বলুন',
    said: 'স্পিকার বলেছে।',
    noAnswer: 'স্পিকার সাড়া দেয়নি। হয়তো এখন ব্যস্ত আছে, আবার চেষ্টা করুন।',
    noSession: 'স্পিকারের সাথে কোনো সক্রিয় সেশন নেই।',
    failed: 'হয়নি। আবার চেষ্টা করুন।',
    voiceLabel: 'কার ভয়েসে',
    voiceOwn: 'চরিত্রের ভয়েসে',
    voiceAlice: 'স্পিকারের ভয়েসে',
    onStation: 'স্পিকারে বাজবে।',
    onComputer: 'এই কম্পিউটারে বাজবে।',
    onComputer__mac: 'এই Mac-এ বাজবে।',
    saying: 'বলছি…',
    saidHere: 'বলা হয়েছে।',
    noOwnVoiceHere: 'এই কম্পিউটারের নিজের কোনো ভয়েস নেই। “সেটিংস” → “Deevi”-তে একটি বেছে নিন।',
    noOwnVoiceHere__mac: 'এই Mac-এর নিজের কোনো ভয়েস নেই। “সেটিংস” → “Deevi”-তে একটি বেছে নিন।',
    rowTitle: 'টেক্সট বলুন',
    rowSub: 'আপনি যা লিখবেন, DuoWave তাই বলবে',
};

export default bn;

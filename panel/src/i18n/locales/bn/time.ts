// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'বাড়ির দিন, তাতে নীরব সময় দেখানো',
    night: 'নীরব',
    day: 'DuoWave নিজে থেকে কথা বলতে পারে',
    dayAll: 'নীরব সময় নেই',
    fromChip: 'শুরু',
    toChip: 'শেষ',
    fromLabel: 'নীরব সময় শুরু',
    toLabel: 'নীরব সময় শেষ',
    now: (time: string) => `এখন ${time}`,
    dnd: 'বিরক্ত করবেন না',
    dndOn: (at: string) => `${at} পর্যন্ত নীরবতা: DuoWave, এজেন্ট আর অ্যাপ শুধু উত্তর দেয়। খবর অপেক্ষা করবে।`,
    dndOff: 'এখনই নীরবতা দরকার হলে চালু করুন। ১২ ঘণ্টা পরে নিজেই বন্ধ হবে।',
    quiet: 'নীরব সময়',
    quietAbout: 'এই সময়ে DuoWave, এজেন্ট আর অ্যাপগুলো শুধু উত্তর দেয়, নিজে থেকে কখনও কথা বলে না। খবর সকাল পর্যন্ত অপেক্ষা করে।',
    quietOff: 'বন্ধ: DuoWave, এজেন্ট আর অ্যাপগুলো যেকোনো সময় কথা বলতে পারে।',
    when: 'কখন নীরব',
    until: 'থেকে',
    zone: 'টাইম জোন',
    zoneAbout: 'নীরব সময়, সময়সূচি, রাতের কাজ আর উত্তরে বলা সময় এটি মেনে চলে।',
    zoneOwn: 'এই কম্পিউটারের মতো',
    zoneOwn__mac: 'এই Mac-এর মতো',
    zoneOwnStation: 'স্পিকারের মতো',
    zoneNone: 'বেছে নেওয়া হয়নি',
    zoneNoneAbout: 'এই কম্পিউটার তার টাইম জোন জানায়নি। আপনি কোথায় থাকেন বেছে নিন।',
    zoneNoneAbout__mac: 'এই Mac তার টাইম জোন জানায়নি। আপনি কোথায় থাকেন বেছে নিন।',
    zonePick: 'টাইম জোন বেছে নিন',
    zoneSearch: 'শহর বা দেশ',
    zoneNotFound: 'কিছু পাওয়া যায়নি। কোনো দেশ বা বড় শহর লিখে দেখুন।',
    zoneMore: (n: number) => `প্রথম ${n}টি দেখানো হচ্ছে। খোঁজ আরও নির্দিষ্ট করুন।`,
    nightWork: 'রাতের কাজ',
    nightAbout: 'আপনি ঘুমালে Deevi স্মৃতি আর শিক্ষাগুলো গুছিয়ে রাখে।',
    schedule: 'সময়সূচি',
    toTime: 'নীরব সময় ও সময়সূচি',
    toTimeSub: 'এজেন্ট কখন চুপ থাকে, তার নজরদারি, রিমাইন্ডার আর সময় ধরে কাজ',
};

export default words;

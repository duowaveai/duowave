// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const bn: PartialTranslation<typeof ru> = {
    modeRelay: 'স্পিকার',
    modeGateway: 'স্পিকার + আপনার AI',
    modeOwn: 'আপনার AI',
    modeUnavailable: 'এই মোড এখানে এখন চালু করা যাবে না।',
    modeGroup: 'কে উত্তর দেবে',
    switching: 'পাল্টাচ্ছি — স্পিকার কয়েক সেকেন্ডে আবার সংযুক্ত হবে…',
    reconnecting: 'স্পিকার নতুন মোডে আবার সংযুক্ত হচ্ছে…',
    collapse: 'গুটান',
    more: 'আরও',
    adminSwitches: ' এটি একজন অ্যাডমিন পাল্টান।',
    yandexEar: 'স্পিকারের ক্লাউড শোনা',
    yandexEarNote: 'নিজের শোনা না থাকলে স্পিকারের ক্লাউড প্রশ্নটি চিনে নেয়, আর উত্তর দেয় আপনার AI। এর জন্য ভয়েস স্পিকারের ক্লাউডে যায়।',
    autoNow: (mode, reason, since, from) => `এখন “${mode}”: ${since} থেকে ${reason}। “${from}” আবার পাওয়া গেলে ফিরে যাব।`,
    stayIn: (mode) => `“${mode}”-এ থাকুন`,
    warnTitle: 'স্পিকারের ভয়েস বাছাই করা — স্পিকারের ক্লাউড ছাড়া এটি বাজবে না',
    warnText: '“আপনার AI” মোডে এর বদলে আমাদের ভয়েস বলবে (নিজের ভয়েস সার্ভার না থাকলে স্পিকার নীরব থাকবে)। নিজের ভয়েস বাছাই করুন — বা এভাবেই এগোন।',
    pickOwnVoice: 'নিজের ভয়েস বাছাই করুন',
    proceed: 'এগোন',
    cancel: 'বাতিল',
    whoAnswered: 'কে কত উত্তর দিয়েছে',
    relayObserves: '“স্পিকার” মোড: স্পিকার উত্তর দেয়, DuoWave শুধু দেখে।',
    warmingUp: 'DuoWave চালু হচ্ছে — এক সেকেন্ডে এটি দেখা যাবে।',
    legendOwn: 'নিজের',
    legendYandex: 'স্পিকার',
    legendOff: 'বন্ধ',
    capabilities: (n) => `${n} ${plural(n, { one: 'ক্ষমতা', other: 'ক্ষমতা' })}`,
    sayToStation: 'স্পিকারকে কিছু বলুন — কে উত্তর দিয়েছে তা এখানে দেখা যাবে।',
    servedSince: (own, yandex) => `চালু হওয়া থেকে: আমরা — ${own} · স্পিকার — ${yandex}`,
    couldNot: (n) => ` · পারেনি — ${n}`,
    recentRequests: 'সাম্প্রতিক অনুরোধ',
    conversationHistory: 'কথোপকথনের ইতিহাস',
    notYet: 'এখনও সমর্থিত নয়',
    allCount: (n) => `সব ${n}`,
    quoted: (text) => `“${text}”`,
};

export default bn;

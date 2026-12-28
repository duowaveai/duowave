// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const bn: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `“${name}” ব্লক করবেন?`,
    blockText: 'আপনি আবার অনুমতি না দেওয়া পর্যন্ত এটি উত্তর দেওয়া বন্ধ রাখবে।',
    blockOk: 'ব্লক করুন',
    addressUnknown: 'ঠিকানা অজানা',
    lastSeen: (address, ago) => `${address} · দেখা গেছে ${ago}`,
    feedNoAnswer: (error) => `ফিড উত্তর দেয়নি: ${error}`,
    latestInstalled: 'সর্বশেষ সংস্করণ ইনস্টল করা আছে।',
    installTitle: (version) => `সংস্করণ ${version} ইনস্টল করবেন?`,
    installTextStation: 'DuoWave রিস্টার্ট হবে, স্পিকার নিজেই আবার সংযোগ নেবে।',
    installTextDevice: 'DuoWave রিস্টার্ট হবে, প্যানেল নিজেই এর জন্য অপেক্ষা করবে।',
    installTextFromComputer: 'স্পিকার চালানো কম্পিউটারটি এটি ইনস্টল করবে: সেটিংসের একটি কপি নেবে, নতুন সংস্করণ RAM থেকে চেষ্টা করবে এবং DuoWave রিস্টার্ট করবে। স্পিকার নিজেই আবার সংযোগ নেবে।',
    fromComputerStarted: 'কম্পিউটার স্পিকারে নতুন সংস্করণ ইনস্টল করছে — প্রায় এক মিনিট।',
    installOk: 'ইনস্টল করুন',
    updates: 'আপডেট',
    version: (version) => `সংস্করণ ${version}`,
    urgent: 'জরুরি আপডেট',
    urgentText: 'এটি এই সংস্করণে কিছু গুরুত্বপূর্ণ ঠিক করে।',
    urgentAuto: 'DuoWave এক ঘণ্টার মধ্যে নিজেই এটি ইনস্টল করবে; আপনি এখনই করতে পারেন।',
    urgentManual: 'যত তাড়াতাড়ি সম্ভব এটি ইনস্টল করুন।',
    availableVersion: 'সংস্করণ পাওয়া যাচ্ছে: ',
    noFeed: 'কোনো রিলিজ ফিড সেট করা নেই: DuoWave আপডেট খোঁজে না।',
    checking: 'নতুন সংস্করণ খোঁজা হচ্ছে…',
    noNewVersions: (ago: string) => `নতুন ভার্সন নেই, ${ago} দেখা হয়েছে`,
    notChecked: 'এখনও খোঁজা হয়নি।',
    installing: 'ইনস্টল হচ্ছে। DuoWave রিস্টার্ট হবে এবং কয়েক সেকেন্ডে ফিরে আসবে।',
    trialTrying: (version, until) =>
        `স্পিকারের মেমোরি থেকে সংস্করণ ${version} ${until} পর্যন্ত পরীক্ষা করা হচ্ছে। ব্যর্থ হলে স্পিকার নিজেই আগেরটায় ফিরে যাবে।`,
    trialWaiting: (version) =>
        `সংস্করণ ${version} পরীক্ষায় উত্তীর্ণ হয়ে আগেরটার জায়গা নিয়েছে: স্পিকার শান্ত হলে DuoWave কয়েক সেকেন্ডের জন্য রিস্টার্ট হবে।`,
    trialStuck: (version, why) => `সংস্করণ ${version} মেমোরি থেকে চলছে কিন্তু এখনও ডিস্কে লেখা হয়নি: ${why}`,
    trialAppsPaused: 'পরীক্ষার জন্য স্পিকারের অ্যাপগুলো বন্ধ আছে, সেগুলো নিজেই আবার চালু হবে।',
    check: 'খুঁজুন',
    installingShort: 'ইনস্টল হচ্ছে…',
    updateWindowTitle: (version: string) => `${version}-এ আপডেট হচ্ছে`,
    updateWindowStarting: 'ডাউনলোড শুরু হচ্ছে…',
    updateWindowDownloaded: (done: string, total: string) => `${total} MB-এর মধ্যে ${done} MB ডাউনলোড হয়েছে`,
    updateWindowDownloadedSoFar: (done: string) => `${done} MB ডাউনলোড হয়েছে`,
    updateWindowInstalling: 'নতুন সংস্করণ ইনস্টল হচ্ছে…',
    updateWindowRestarting: 'DuoWave রিস্টার্ট হচ্ছে। প্যানেল নিজেই ফিরে আসবে।',
    updateWindowKeepOn: 'কম্পিউটার চালু এবং DuoWave খোলা রাখুন। সব প্রস্তুত হলে অ্যাপ নিজেই রিস্টার্ট হবে।',
    updateWindowHide: 'লুকান',
    updateWindowFailed: 'আপডেট ইনস্টল হয়নি',
    updateWindowRetry: 'আবার চেষ্টা করুন',
    updateWindowDone: (version: string) => `হয়ে গেছে: সংস্করণ ${version} ইনস্টল হয়েছে`,
    update: 'আপডেট করুন',
    updateBoth: (version) => `কম্পিউটার ও স্পিকার ${version}-এ আপডেট করুন`,
    installTextComputerFirst:
        'কম্পিউটার স্পিকারকে শুধু নিজের সংস্করণ দেয়, আর সেটি এর চেয়ে পুরোনো। প্রথমে এই কম্পিউটারের DuoWave আপডেট হবে — এটি রিস্টার্ট হবে, উইন্ডো আবার খুলবে। তারপর কম্পিউটার নিজেই স্পিকারে নতুন সংস্করণ ইনস্টল করবে: সেটিংসের একটি কপি নেবে, RAM থেকে চেষ্টা করবে এবং DuoWave রিস্টার্ট করবে। আর কিছু টিপতে হবে না।',
    computerFirstStarted: (version) => `এই কম্পিউটারের DuoWave আপডেট হচ্ছে। এটি ${version} চালু হলে স্পিকার নিজেই পরে আপডেট হবে।`,
    followsComputer: (version) => `কম্পিউটারের পরে স্পিকার ${version}-এ আপডেট হবে — নিজেই, কম্পিউটার নতুন সংস্করণ চালু করলে।`,
    stationAhead: (station, computer) =>
        `স্পিকারে DuoWave ${station} চলছে, এই কম্পিউটারের (${computer}) চেয়ে নতুন। কম্পিউটারে DuoWave আপডেট করুন।`,
    computerFailed: (error) => `কম্পিউটার স্পিকার আপডেট করতে পারেনি: ${error}`,
    installTextOwn: 'এই কম্পিউটারের DuoWave রিস্টার্ট হবে, উইন্ডো আবার খুলবে।',
    urgentByComputer: 'স্পিকার চালানো কম্পিউটার অনলাইনে থাকলে নিজেই এটি ইনস্টল করবে; আপনিও এখন করতে পারেন।',
    installAlone: 'কম্পিউটার ছাড়া ইনস্টল করুন',
    installAloneTitle: (version) => `কম্পিউটার ছাড়া ${version} ইনস্টল করবেন?`,
    installAloneText:
        'সাধারণত স্পিকার চালানো কম্পিউটারই এটি আপডেট করে: সেটিংসের একটি কপি নেয় এবং নিজের সংস্করণ ইনস্টল করে। এটি ছাড়া স্পিকার নিজেই রিলিজ থেকে নতুন সংস্করণ ডাউনলোড করবে, সই যাচাই করবে এবং RAM থেকে চেষ্টা করবে — ব্যর্থ হলে স্পিকার আগেরটায় ফিরে যাবে। কম্পিউটার ফিরে এলে তাতেও DuoWave আপডেট করুন।',
};

export default bn;

// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const bn: PartialTranslation<typeof ru> = {
    backendMetal: 'Mac-এর GPU-তে',
    backendVulkan: 'GPU-তে',
    backendCuda: 'NVIDIA GPU-তে',
    backendRocm: 'AMD GPU-তে',
    backendCpu: 'CPU-তে',
    backendThis: 'এই কম্পিউটারে',
    backendThis__mac: 'এই Mac-এ',

    downloading: (done: number, total: number) => `মডেল ডাউনলোড হচ্ছে · ${done} / ${total} MB`,
    loadingWhile: (serving: string) => `${serving} কাজ চালিয়ে যাচ্ছে, ততক্ষণে নতুন মডেল লোড হচ্ছে`,
    loading: 'মডেল লোড হচ্ছে…',
    readyHere: (where: string, device: string, fallback: string) => `এখানে চলছে, ${where}${device}${fallback}`,
    gpuFailed: ', GPU কাজ করেনি',
    failedServing: (serving: string) => `${serving} চলছে, তবে নতুনটি চালু হয়নি`,
    failed: 'চলছে না',
    noModel: 'কোনো মডেল নির্বাচন করা হয়নি',

    titleFailed: 'শোনা শুরু হয়নি',
    titleSetup: 'শোনার প্রস্তুতি চলছে',
    downloadingNote: 'স্পিচ রিকগনিশন মডেল একবারই ডাউনলোড হবে। এরপর এটি এই কম্পিউটারেই, ইন্টারনেট ছাড়া চলবে।',
    downloadingNote__mac: 'স্পিচ রিকগনিশন মডেল একবারই ডাউনলোড হবে। এরপর এটি এই Mac-এই, ইন্টারনেট ছাড়া চলবে।',
    progressLabel: 'রিকগনিশন মডেল',
    notStarted: 'রিকগনিশন শুরু হয়নি।',
    listening: (serving: string) => `আপাতত ${serving} শুনছে।`,
    retrying: 'আবার চেষ্টা হচ্ছে…',
    retry: 'আবার চেষ্টা করুন',
};

export default bn;

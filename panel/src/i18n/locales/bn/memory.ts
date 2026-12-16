// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const bn: PartialTranslation<typeof ru> = {
    pressureNormal: 'মেমোরি যথেষ্ট আছে',
    pressureWarn: 'মেমোরি কম আছে',
    pressureCritical: 'মেমোরি খুবই কম আছে',
    segSystem: 'সিস্টেম ও স্পিকার',
    segGateway: 'DuoWave',
    segPlugins: 'অ্যাপ',
    segFree: 'খালি',
    title: 'স্পিকারের রিসোর্স',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `অ্যাপগুলোর জন্য ${budget} MB মেমোরি রাখা হয়েছে। একটি অ্যাপ শুধু লোড থাকার সময়ই নিজের অংশ ব্যবহার করে। বসে থাকা অ্যাপগুলো আনলোড হয়ে মেমোরি খালি করে। সিস্টেম ও স্পিকারের জন্য ${reserve} MB আলাদা রাখা হয়েছে।`,
    actionWarn: ' মেমোরি খুব কম হলে অ্যাপ বন্ধ হয় না, প্যানেল শুধু সতর্ক করে।',
    actionOff: ' মেমোরি খুব কম হলে লোড করা অ্যাপগুলোর মধ্যে সবশেষে চালু করাটি নিজে থেকেই বন্ধ হয়ে যায়।',
    disk: (free: number, packages: number, reserve: number) =>
        `স্টোরেজ: ${free} MB খালি, অ্যাপগুলো ${packages} MB নিয়েছে, আর ${reserve} MB DuoWave আপডেটের জন্য রাখা হয়েছে।`,
    pictures: (used: string, limit: string | null) => `অ্যাপের ছবি: ${used} MB${limit ? ` of ${limit}` : ''}।`,
    lineMemory: (used: string, budget: number) => `মেমোরি ${used} of ${budget} MB`,
    lineBudget: (budget: number) => `মেমোরি বাজেট ${budget} MB`,
    lineCalls: (n: number) => `কল ${n}`,
    lineErrors: (n: number) => `ত্রুটি ${n}`,
};

export default bn;

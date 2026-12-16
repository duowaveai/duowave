// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const bn: PartialTranslation<typeof ru> = {
    title: 'ক্লাউড ভয়েস',
    forApps: 'অ্যাপের জন্য',
    intro: 'অ্যাপগুলো তাদের কথাগুলো কম্পিউটারের ভয়েসে বলে, আর কী থাকলে ক্লাউড ভয়েসেও। কথার লেখা প্রোভাইডারের কাছে যায় এবং আপনার প্ল্যান খরচ করে, তাই প্রতিটি অ্যাপ আগে আপনার “হ্যাঁ” চায়।',
    keySet: (hint: string) => `কী …${hint}`,
    noKey: 'কী নেই',
    cloud: 'ক্লাউড',
    paid: 'পেইড',
    connected: 'সংযুক্ত',
    check: 'পরীক্ষা করুন',
    works: (voices: number) => `কাজ করছে। ভয়েস: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${limit} ${unit} এর মধ্যে ${left} ${unit} বাকি${tier ? `, প্ল্যান ${tier}` : ''}`,
    newKey: 'নতুন কী',
    keyOf: (title: string) => `${title} কী`,
    save: 'সেভ করুন',
    removeKey: 'কী সরান',
    whereKey: 'কোথায় কী পাবেন',
    keyByPeople: 'সংযোগের অনুমতি থাকা ব্যক্তি কীটি পেস্ট করেন।',
    removeTitle: (title: string) => `${title} কী সরাবেন?`,
    removeText: 'অ্যাপগুলো আর তার ভয়েসে কথা বলবে না।',
    remove: 'সরান',
    removed: 'কী সরানো হয়েছে।',
};

export default bn;

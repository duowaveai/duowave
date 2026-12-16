// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const bn: PartialTranslation<typeof ru> = {
    save: 'সংরক্ষণ করুন',
    cancel: 'বাতিল করুন',
    close: 'বন্ধ করুন',
    delete: 'মুছুন',
    remove: 'সরান',
    add: 'যোগ করুন',
    edit: 'সম্পাদনা করুন',
    retry: 'আবার চেষ্টা করুন',
    back: 'পিছনে',
    next: 'পরবর্তী',
    done: 'হয়ে গেছে',
    yes: 'হ্যাঁ',
    no: 'না',
    ok: 'ঠিক আছে',
    on: 'চালু',
    off: 'বন্ধ',
    enable: 'চালু করুন',
    disable: 'বন্ধ করুন',
    loading: 'লোড হচ্ছে…',
    wait: 'এক মুহূর্ত…',
    saved: 'সংরক্ষিত হয়েছে',
    error: 'ত্রুটি',
    errorCode: (status: number) => `ত্রুটি ${status}`,
    gatewayUnavailable: 'হাবে পৌঁছানো যাচ্ছে না — আবার চেষ্টা করুন।',
    notFromGateway: 'ফাইলটি হাব থেকে নয়',
    stationAnswersAgain: 'স্পিকার আবার উত্তর দিচ্ছে — আবার চেষ্টা করুন।',
    more: 'আরও',
    show: 'দেখান',
    hide: 'লুকান',
    open: 'খুলুন',
    copy: 'কপি করুন',
    copied: 'কপি হয়েছে',
    search: 'খুঁজুন',
    nothingFound: 'কিছু পাওয়া যায়নি',
    language: 'ভাষা',
    minutes: (n: number) => `${n} ${plural(n, { one: 'মিনিট', other: 'মিনিট' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'সেকেন্ড', other: 'সেকেন্ড' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'ঘণ্টা', other: 'ঘণ্টা' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'দিন', other: 'দিন' })}`,
};

export default bn;

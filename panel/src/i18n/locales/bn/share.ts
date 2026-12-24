// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const bn: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'অ্যাপের লিংক অ্যাডমিনই অনুমতি দেন',
    cannotAsk: 'প্যানেল জিজ্ঞেস করতে পারে না',
    badSender: 'from: person বা app/<id>',
    cannotShare: 'প্যানেল “শেয়ার” দেখাতে পারে না',
    fileNotHouse: 'ফাইলটি বাড়ির ফোল্ডারের ঠিকানা হতে হবে: files/…',
    nothingToSend: 'পাঠানোর কিছু নেই: address বা text দরকার',
    cannotRecord: 'প্যানেল রেকর্ড করতে পারে না',
    folderNotHouse: 'ফোল্ডারটি বাড়ির ফোল্ডারের ঠিকানা হতে হবে: files/…',
    recordCancelled: 'রেকর্ডিং বাতিল হয়েছে',
    recordBusy: 'ইতিমধ্যে রেকর্ডিং চলছে',
    draftNoShare: 'খসড়া পাঠায় না',
    draftNoFolder: 'খসড়ার নিজের কোনো ফোল্ডার নেই',
    draftSettings: 'খসড়ার সেটিংস ওয়ার্কশপে বদলানো হয়',
    settingsAdminOnly: 'অ্যাপের সেটিংস অ্যাডমিনই বদলান',
    title: 'শেয়ার',
    textOnly: 'টেক্সট',
    fileNotReady: (why: string) => `ফাইল প্রস্তুত নয়: ${why}`,
    menuFailed: (why: string) => `মেনু খোলেনি: ${why}`,
    savedToVideos: (name: string) => `“ভিডিও”-তে সেভ হয়েছে: ${name}`,
    downloaded: 'ডাউনলোড হয়েছে',
    textCopied: 'টেক্সট কপি হয়েছে',
    copyRefused: 'ব্রাউজার কপি করতে দেয়নি। টেক্সট বেছে নিয়ে নিজে কপি করুন।',
    pageOpened: (title: string, fromApp: boolean) =>
        `“${title}” পৃষ্ঠা নতুন ট্যাবে খুলেছে: সেখানে ফাইল বাছুন ${fromApp ? '“ভিডিও” বা ডাউনলোড থেকে' : 'আপনার ফোল্ডার থেকে'}।`,
    sent: (title: string) => `পাঠানো হয়েছে: ${title}`,
    done: 'হয়ে গেছে',
    sendMenu: 'পাঠান…',
    saveToVideos: '“ভিডিও”-তে সেভ করুন',
    download: 'ডাউনলোড',
    copyText: 'টেক্সট কপি করুন',
    sending: 'পাঠানো হচ্ছে…',
    gatewaySendsTitle: 'DuoWave পাঠাবে',
    pagesTitle: 'প্ল্যাটফর্মে ফাইল নিজে আপলোড করুন',
    send: 'পাঠান',
    openPage: 'খুলুন',
    recordTitle: 'নিজের ভয়েসে রেকর্ড করুন',
    upTo: (seconds: number) => `${seconds} সেকেন্ড পর্যন্ত`,
    saving: 'সেভ হচ্ছে…',
    record: 'রেকর্ড',
    stop: (seconds: number) => `থামান · ${seconds} সেকেন্ড`,
    cancel: 'বাতিল',
    micToApp: 'মাইক্রোফোন প্যানেল খোলে, অ্যাপের উইন্ডো সেটা পায় না। রেকর্ডিং অ্যাপের ফোল্ডারে যায়।',
    intoFolder: (name: string) => `রেকর্ডিং “${name}”-এ যাবে।`,
    asks: (title: string) => `“${title}” চাইছে`,
    once: 'একবার উত্তর দিন, এরপর আর কোনো প্রশ্ন নেই। অ্যাপের “লিংক”-এ বদলাতে পারবেন।',
    allowAll: 'সব অনুমতি দিন',
    notNow: 'এখন নয়',
    leavesHouseShort: 'বাড়ি থেকে বেরিয়ে যায়',
};

export default bn;

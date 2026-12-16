// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const bn: PartialTranslation<typeof ru> = {
    closed: 'উইন্ডো বন্ধ হয়েছে',
    stopped: 'উইন্ডো খুব ঘন ঘন লিখছিল, তাই এটি থামানো হয়েছে।',
    failed: (why: string) => `উইন্ডো খোলেনি। ${why}`,
    fullscreen: 'পুরো স্ক্রিনে',
    inline: 'পুরো স্ক্রিন বন্ধ করুন',
    close: 'উইন্ডো বন্ধ করুন',
    frameTitle: (tool: string, server: string) => `উইন্ডো “${tool}”, সার্ভার “${server}”`,
    asked: (list: string) => `উইন্ডোর আরও ঠিকানা দরকার: ${list}। এগুলি “সংযোগ”-এ অনুমতি দিতে পারবেন।`,
    callTitle: 'উইন্ডো একটি টুল চালাতে চায়',
    callOk: 'চালান',
    messageTitle: 'উইন্ডো কথোপকথনে লিখতে চায়',
    messageOk: 'পাঠান',
    linkTitle: 'লিংক খুলবেন?',
    linkText: (server: string, url: string) => `“${server}”-এর উইন্ডো ${url} খুলছে`,
    linkOk: 'খুলুন',
    declined: 'ব্যক্তি রাজি হননি।',
    appFrameTitle: (title: string) => `উইন্ডো “${title}”`,
    appFailed: (why: string) => `উইন্ডো খোলেনি: ${why}`,
    appNoResources: 'অ্যাপ উইন্ডো রিসোর্স পড়ে না। অ্যাপ ফাংশন দিয়ে ডেটা নিন।',
    appFileTooBig: 'ছবিটি উইন্ডোর জন্য খুব বড়।',
};

export default bn;

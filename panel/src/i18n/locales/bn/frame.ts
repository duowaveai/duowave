// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const bn: PartialTranslation<typeof ru> = {
    appCrashedLog: 'উইন্ডো: অ্যাপ ক্র্যাশ করেছে',
    appCrashed: 'অ্যাপের উইন্ডো ক্র্যাশ করেছে:',
    moduleNotHere: 'মডিউলটি এই হাবের নয়',
    noPlugin: 'মডিউলটি কোনো প্লাগইন দেয় না: export default definePlugin({…})',
    noPart: (part: string) => `অ্যাপে “${part}” নেই`,
    failed: 'হয়নি',
    noTask: 'কোনো কাজ নেই',
    midiTooBig: 'ফাইলটি ২৫৬ KB-এর বেশি — এটি সাধারণ কোনো সুর নয়।',
    probeSilent: (id: string) => `অ্যাপ ${id}-এর উইন্ডো সাড়া দেয়নি`,
    frameTitle: (id: string) => `অ্যাপ ${id}-এর উইন্ডো`,
    reloadedItself: 'উইন্ডো নিজে থেকেই রিলোড হয়েছে — বন্ধ করা হলো',
    notAFile: 'ফাইল নয়',
    asks: (id: string, title: string) => `“${id}” জিজ্ঞেস করছে: ${title}`,
    didNotOpen: 'উইন্ডো খোলেনি:',
    tileFailed: 'খোলেনি',
};

export default bn;

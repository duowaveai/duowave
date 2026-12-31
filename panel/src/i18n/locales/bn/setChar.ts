// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const bn: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'সাধারণ',
        shorter: 'সংক্ষিপ্ত',
        longer: 'আরও বিস্তারিত',
        jokes: 'মজার সাথে',
        stricter: 'আরও কঠোর',
    },
    mannersNote: 'একটি বোতাম নিচের তিনটি সেটিং একসাথে বসায়। প্রতিটি আলাদাভাবেও বদলানো যায়।',
    path: 'পথ',
    allTitle: 'সব চরিত্র',
    allLead: 'কে উত্তর দিতে পারবে। বাছাই করা চরিত্রটি পরের প্রশ্ন থেকে উত্তর দেবে।',
};

export default bn;

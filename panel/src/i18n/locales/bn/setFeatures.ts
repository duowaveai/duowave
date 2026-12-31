// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'বলুন, আর লেখা আসে কার্সর যেখানে আছে সেখানে।',
    meetings: 'কল রেকর্ড করে আর কী ঠিক হলো তা লেখে।',
    touch: 'আপনার কথামতো স্ক্রিনে ক্লিক করে আর লেখে।',
    needsAccess: 'অনুমতি দরকার',
    unfit: 'এই কম্পিউটারের জন্য নয়',
    unfit__mac: 'এই Mac-এর জন্য নয়',
    recordings: (n: number): string => (n > 0 ? `রেকর্ডিং: ${n}` : 'এখনো কোনো রেকর্ডিং নেই'),

    // What a feature hears with
    auto: 'স্বয়ংক্রিয়',
    thisComputer: 'এই কম্পিউটারে',
    thisComputer__mac: 'এই Mac-এ',
    openPage: (page: string) => `“${page}” খুলুন`,

    // Dictation
    moreDictation: 'ভাষা, কথা চেনা, মাইক্রোফোন, সাউন্ড, লেখা ইনপুট',
    hearing: 'শোনা',
    sound: 'সাউন্ড',
    input: 'ইনপুট',

    // Meeting notes
    moreMeetings: 'কম্পিউটারের শব্দ, ভাষা, মাইক্রোফোন, নোটের ধরন',
    moreMeetings__mac: 'Mac-এর শব্দ, ভাষা, মাইক্রোফোন, নোটের ধরন',
    recent: 'সাম্প্রতিক',
    all: (n: number) => `সব ${n}টি`,
    fewer: 'কম দেখান',
    transcriptAndNotes: 'ট্রান্সক্রিপ্ট ও নোট',

    // ScreenWave
    moreTouch: 'কে ডাকতে পারে, ফোন, অ্যাপের জন্য নোট',
    touchKey: 'এটি চাপুন আর বলুন কী করতে হবে।',
    change: 'বদলান',
    choose: 'বেছে নিন',
    works: 'কীভাবে কাজ করে',
    touchHearing: 'শোনা',
    touchHearingSub: 'কথাবার্তায় যা আপনাকে শোনে, কমান্ডও তা-ই শোনে।',
    touchVoice: 'উত্তরের ভয়েস',
    touchVoiceSub: 'যে ভয়েসে Deevi উত্তর দেয়, সেটিই।',
};

export default words;

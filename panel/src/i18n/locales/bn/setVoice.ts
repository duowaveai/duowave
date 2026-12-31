// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const bn: PartialTranslation<typeof ru> = {
    hearing: 'শোনা',
    duowaveHears: 'ক্লাউডে DuoWave শোনে, আপনার সাবস্ক্রিপশনে। আপনার কথার শব্দ DuoWave-এর ক্লাউডে যাবে।',
    bridge: 'ডাউনলোড হওয়া পর্যন্ত ইন্টারনেট দিয়ে শুনুন',
    choose: 'বেছে নিন',
    downloadModel: (title: string) => `${title} ডাউনলোড করুন`,
    languageNeeds: (language: string) => `“${language}” ভাষার জন্য অন্য মডেল দরকার`,
    languageNeedsSub: 'একবার ডাউনলোড হবে আর নিজেই চালু হবে',
    change: 'বদলান',
    aliceVoice: 'স্পিকার',
    samplePhrase: 'হ্যালো! আমি যে ভয়েসে উত্তর দিই, এমন শোনায়।',
};

export default bn;

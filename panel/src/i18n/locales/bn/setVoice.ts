// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const bn: PartialTranslation<typeof ru> = {
    hearing: 'শোনা',
    voice: 'ভয়েস',
    whereHear: 'কোথায় চিনবে',
    whereHearLabel: 'কোথায় কথা চিনবে',
    whereSpeak: 'কোথায় বলবে',
    whereSpeakLabel: 'কোথায় উত্তর বলবে',
    sideHere: 'কম্পিউটারে',
    sideCloud: 'ক্লাউডে',
    bridge: 'ডাউনলোড হওয়া পর্যন্ত ইন্টারনেট দিয়ে শুনুন',
    cloudService: 'ক্লাউডের সেবা',
    modelServing: 'এখন শুনছে',
    modelBetter: 'আপনার ভাষার জন্য আরও নির্ভুল',
    modelFirst: 'আপনার ভাষার প্রথমটি',
    modelSub: (note: string, mb: number) => `${note}, ${mb} এমবি`,
    modelReady: 'ডাউনলোড হয়েছে',
    choose: 'বেছে নিন',
    download: 'ডাউনলোড করুন',
    chooseModel: (title: string) => `${title} বেছে নিন`,
    downloadModel: (title: string) => `${title} ডাউনলোড করুন`,
    languageNeeds: (language: string) => `“${language}” ভাষার জন্য অন্য মডেল দরকার`,
    languageNeedsSub: 'একবার ডাউনলোড হবে আর নিজেই চালু হবে',
    allHearing: 'সব শোনার মডেল',
    hearingModels: 'শোনার মডেল',
    where: 'কোথায় কাজ করে',
    whereCloud: 'ক্লাউডে',
    whereYandex: 'স্পিকারের ক্লাউড',
    whereNone: 'এখনো কোথাও নয়',
    answerVoice: 'উত্তরের ভয়েস',
    change: 'বদলান',
    noVoice: 'কোনো ভয়েস নেই',
    aliceVoice: 'স্পিকার',
    cloudVoice: 'ক্লাউড ভয়েস',
    computerVoice: 'কম্পিউটারের ভয়েস',
    reading: 'পড়ছি এখন কী শোনা ও বলা হচ্ছে',
    samplePhrase: 'হ্যালো! আমি যে ভয়েসে উত্তর দিই, এমন শোনায়।',
};

export default bn;

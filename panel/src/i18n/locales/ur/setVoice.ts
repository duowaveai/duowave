// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const ur: PartialTranslation<typeof ru> = {
    hearing: 'سماعت',
    voice: 'آواز',
    whereHear: 'کہاں پہچانیں',
    whereHearLabel: 'کہاں بولی پہچانی جائے',
    whereSpeak: 'کہاں بولائیں',
    whereSpeakLabel: 'جوابات کہاں بولائے جائیں',
    sideHere: 'کمپیوٹر پر',
    sideCloud: 'کلاؤڈ میں',
    bridge: 'ڈاؤن لوڈ ہونے تک انٹرنیٹ کے ذریعے سنیں',
    cloudService: 'کلاؤڈ میں سروس',
    modelServing: 'ابھی سن رہا ہے',
    modelBetter: 'آپ کی زبان کے لیے زیادہ درست',
    modelFirst: 'آپ کی زبان کے لیے پہلا',
    modelSub: (note: string, mb: number) => `${note}، ${mb} MB`,
    modelReady: 'ڈاؤن لوڈ ہو گیا',
    choose: 'چنیں',
    download: 'ڈاؤن لوڈ کریں',
    chooseModel: (title: string) => `${title} چنیں`,
    downloadModel: (title: string) => `${title} ڈاؤن لوڈ کریں`,
    languageNeeds: (language: string) => `زبان ”${language}“ کے لیے دوسرا ماڈل چاہیے`,
    languageNeedsSub: 'ایک بار ڈاؤن لوڈ ہو گا اور خود شروع ہو جائے گا',
    allHearing: 'سماعت کے تمام ماڈل',
    hearingModels: 'سماعت کے ماڈل',
    where: 'کہاں کام کرتا ہے',
    whereCloud: 'کلاؤڈ میں',
    whereYandex: 'اسپیکر کا کلاؤڈ',
    whereNone: 'ابھی کہیں نہیں',
    answerVoice: 'جواب کی آواز',
    change: 'بدلیں',
    noVoice: 'کوئی آواز نہیں',
    aliceVoice: 'اسپیکر',
    cloudVoice: 'کلاؤڈ آواز',
    computerVoice: 'کمپیوٹر آواز',
    reading: 'پڑھ رہا ہے کہ ابھی کیا سنتا اور بولتا ہے',
    samplePhrase: 'سلام! یہ اس آواز کی طرح ہے جس میں میں جواب دیتا ہوں۔',
};

export default ur;

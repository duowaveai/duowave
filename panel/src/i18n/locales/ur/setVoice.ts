// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const ur: PartialTranslation<typeof ru> = {
    hearing: 'سماعت',
    duowaveHears: 'کلاؤڈ میں DuoWave سنتا ہے، آپ کی سبسکرپشن سے۔ آپ کے جملوں کی آواز DuoWave کے کلاؤڈ میں جائے گی۔',
    bridge: 'ڈاؤن لوڈ ہونے تک انٹرنیٹ کے ذریعے سنیں',
    choose: 'چنیں',
    downloadModel: (title: string) => `${title} ڈاؤن لوڈ کریں`,
    languageNeeds: (language: string) => `زبان ”${language}“ کے لیے دوسرا ماڈل چاہیے`,
    languageNeedsSub: 'ایک بار ڈاؤن لوڈ ہو گا اور خود شروع ہو جائے گا',
    change: 'بدلیں',
    aliceVoice: 'اسپیکر',
    samplePhrase: 'سلام! یہ اس آواز کی طرح ہے جس میں میں جواب دیتا ہوں۔',
};

export default ur;

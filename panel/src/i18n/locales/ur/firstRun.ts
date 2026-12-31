// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const ur: PartialTranslation<typeof ru> = {
    title: (name: string) => `اسپیکر “${name}” پر پہلے ہی DuoWave چل رہا ہے`,
    about: 'اسپیکر خود جواب دیتا ہے، اس وقت بھی جب کمپیوٹر سو رہا ہو۔ یہ کمپیوٹر آن ہونے پر اس کی مدد کر سکتا ہے: بات پہچاننا، جواب بولنا، بھاری کام اٹھانا، ترتیبات کے بیک اپ رکھنا۔ DuoWave کو بعد میں کمپیوٹر پر لے جا سکتے ہیں: ”ترتیبات“ ← اسپیکر کا صفحہ ← ”دوسرا ہب چنیں“۔',
    about__mac: 'اسپیکر خود جواب دیتا ہے، اس وقت بھی جب Mac سو رہا ہو۔ یہ Mac آن ہونے پر اس کی مدد کر سکتا ہے: بات پہچاننا، جواب بولنا، بھاری کام اٹھانا، ترتیبات کے بیک اپ رکھنا۔ DuoWave کو بعد میں Mac پر لے جا سکتے ہیں: ”ترتیبات“ ← اسپیکر کا صفحہ ← ”دوسرا ہب چنیں“۔',
    help: 'اسپیکر کے Turbo کے طور پر کمپیوٹر',
    help__mac: 'اسپیکر کے Turbo کے طور پر Mac',
    moreStations: (names: string) => `DuoWave والے مزید اسپیکر: ${names}۔`,
};

export default ur;

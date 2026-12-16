// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const ur: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'کی بورڈ',

    // midi.ts
    noBrowserMidi: 'اس ونڈو میں براؤزر کا MIDI نہیں ہے (DuoWave ایپ، Safari): کی بورڈ خود کمپیوٹر سنتا ہے۔',
    httpNoMidi: 'گھر کے پتے (http) پر براؤزر صفحے کو MIDI نہیں دیتا: پینل اُس کمپیوٹر پر کھولیں جس سے کی بورڈ لگا ہے۔',
    exampleKeyboard: 'مثال: اسکرین پر کی بورڈ۔ آپ کا اپنا کی بورڈ ”ہاں“ کے بعد جڑے گا۔',
    gatewayNoKeyboardBrowser: 'ہب سے کوئی کی بورڈ نہیں لگا۔ کیا کی بورڈ اسی ڈیوائس سے ہے؟ اسے براؤزر کے ذریعے جوڑیں۔',
    gatewayNoKeyboard: 'ہب سے کوئی کی بورڈ نہیں لگا۔',
    plugKeyboardBrowser: 'کی بورڈ اُس کمپیوٹر سے لگائیں جس پر DuoWave چل رہا ہے (USB)۔ کیا کی بورڈ اسی ڈیوائس سے ہے؟ اسے براؤزر کے ذریعے جوڑیں۔',
    plugKeyboard: 'کی بورڈ اُس کمپیوٹر سے لگائیں جس پر DuoWave چل رہا ہے (USB)۔',
    midiDenied: 'براؤزر نے MIDI کی اجازت نہیں دی: اجازت سائٹ کی ترتیبات میں ہے (ایڈریس بار میں تالے کی علامت)۔',
    browserNoKeyboard: 'براؤزر کی بورڈ نہیں دیکھ رہا: اسے اسی ڈیوائس سے لگائیں۔',
    midiTooBig: 'فائل 256 KB سے بڑی ہے — یہ کوئی سادہ دھن نہیں ہے۔',

    // index.tsx
    fnFailed: (fn: string) => `${fn} چلا نہیں`,
    appOffOnStation: (title: string) => `ایپ ”${title}“ اسپیکر پر بند ہے۔`,
};

export default ur;

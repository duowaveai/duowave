// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const words: PartialTranslation<typeof ru> = {
    mic: {
        check: 'جانچیں',
        stop: 'بس',
        idle: 'جانچیں دبائیں اور چند لفظ کہیں۔',
        listening: 'میں آپ کو سنتا ہوں۔ کچھ کہیں۔ پٹی دکھاتی ہے کہ آپ کتنی اچھی طرح سنیں جا رہے ہیں۔',
        heard: 'آپ اچھی طرح سنی جا رہے ہیں۔ کہیں کچھ ریکارڈ نہیں ہوتا۔',
        level: 'آواز کی سطح',
        unavailable: 'یہاں مائیکروفون دستیاب نہیں ہے۔',
        output: 'اسپیکرز',
        outputSystem: 'جیسے سسٹم میں ہے',
        listen: 'سنیں',
        chimed: 'آواز نہیں آئی؟ دوسرے اسپیکرز چنیں۔',
    },
    hello: {
        listening: 'سن رہا ہوں…',
        keyOwn: 'اپنی',
        keyPress: 'کیریں دبائیں…',
        atTalk: 'بات کرنے کے لیے',
        atDictation: 'ڈکٹیشن کے لیے',
        atTalkHint: 'یہ کلید بات کرنے کے پاس ہے',
        atDictationHint: 'یہ کلید ڈکٹیشن کے پاس ہے',
        heard: 'سنا',
        thought: 'سوچا',
        said: 'کہا',
        pendingHeard: 'پہچان رہا ہوں…',
        pendingThought: 'سوچ رہا ہوں…',
        pendingSaid: 'جواب زبان سے کہہ رہا ہوں…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'سب کام کر رہا ہے۔ کچھ اور کہیں یا مثالیں دیکھیں۔',
        textOnly: 'جواب متن میں آیا: آواز ابھی تیار نہیں ہے۔',
        notReady: 'جب تک یہ تیار ہو، آپ آگے بڑھ سکتے ہیں۔',
    },
    tools: {
        looking: 'اس کمپیوٹر پر اوزار ڈھونڈ رہا ہوں…',
        looking__mac: 'اس Mac پر اوزار ڈھونڈ رہا ہوں…',
        pluginRun: 'چلائیں',
        pluginCancel: 'ابھی نہیں',
        pluginRunning: 'چل رہا ہے…',
        pluginByHand: 'انہیں خود ٹرمینل میں چلائیں:',
        pluginMoves: 'Claude Code ابھی اس کمپیوٹر کے ایک اور DuoWave سے جڑا ہے۔ نیچے دیے گئے کمانڈز اسے یہاں لے آئیں گے۔',
        pluginMoves__mac: 'Claude Code ابھی اس Mac کے ایک اور DuoWave سے جڑا ہے۔ نیچے دیے گئے کمانڈز اسے یہاں لے آئیں گے۔',
        copy: 'نقل کریں',
        copied: 'نقل ہو گیا',
    },
};

export default words;

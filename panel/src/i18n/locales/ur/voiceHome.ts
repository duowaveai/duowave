// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const ur: PartialTranslation<typeof ru> = {
    pageVoice: 'آواز',
    pageVoiceSub: 'کون بولتا ہے، ماڈل، آپ کی اپنی آواز',
    pageHearing: 'سننا',
    pageHearingSub: 'کس سے سنتے ہیں، ماڈل، لفظ',

    waitTitle: 'آواز انتظار میں ہے',
    waitPill: (name: string) => `${name} آپ کے فیصلے کا انتظار کر رہا ہے`,
    waitPillFailed: (name: string) => `${name}: آواز شروع نہیں ہوئی`,
    waitPillModel: (name: string, model: string) => `${name}: ${model} لگا رہا ہوں`,
    waitPillAnyModel: (name: string) => `${name}: آواز کا ماڈل لگا رہا ہوں`,
    waitPillBackup: (name: string) => `${name}: بیک اپ آواز لگا رہا ہوں`,
    backupCant: (name: string) => `${name} کی آواز اس کمپیوٹر پر نہیں چلے گی۔`,
    backupCant__mac: (name: string) => `${name} کی آواز اس Mac پر نہیں چلے گی۔`,
    backupInstall: (name: string, voice: string) => `بیک اپ آواز ${voice} لگا رہا ہوں۔ یہاں ${name} اسی سے بولے گا۔`,
    backupChip: (name: string) => `${name} · بیک اپ آواز`,
    waitPillFile: (name: string) => `${name}: آواز ڈاؤن لوڈ کر رہا ہوں`,
    waitPillImprint: (name: string) => `${name}: آواز لی رہا ہوں`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'ایک آواز آپ کے فیصلے کا انتظار کر رہی ہے',
    waitOn: (computer: string) => `”${computer}“ پر`,
    waitMeanwhile: 'جب تک آپ جواب نہ دیں، پرانی آواز بولتی رہے گی۔',
    waitLater: 'بعد میں فیصلہ کریں',
    waitAdminOnly: 'صرف مالک جواب دے سکتا ہے۔',

    modelTitle: (name: string) => `”${name}“ کی آواز کا ماڈل`,
    modelSub: (computer: string) => `”${computer}“ پر سنائی دیتا ہے`,
    modelNow: (engine: string, state: string) => `ابھی ${engine}، ${state}`,
    modelApply: (engine: string) => `${engine} پر لے جائیں`,
    modelApplied: 'انتخاب محفوظ ہو گیا: ماڈل کمپیوٹر پر لگ جائے گا اور آواز خود بدل جائے گی۔',
    modelAway: 'آواز والا کمپیوٹر آف لائن ہے۔ جب یہ واپس آئے تو آپ ماڈل چن سکتے ہیں۔',
    modelNone: 'کمپیوٹر پر ایسا کوئی ماڈل نہیں جس پر یہ آواز چل سکے، اس لیے بیک اپ آواز بولتی ہے۔',
    modelNoRoom: (list: string, free: string) => `یہ ڈسک پر جگہ نہیں لیتے: ${list}۔ ${free} GB خالی ہیں۔`,
    ownHereOnly: 'اپنی آواز Turbo کمپیوٹر پر ریکارڈ ہوتی ہے۔ اس پر DuoWave کھولیں: ”ترتیبات“ ← ”Deevi“۔',

    ownRowSub: 'آپ کی ریکارڈنگ سے بنی آواز',
    ownCount: (n: number) => `لی گئی آوازیں: ${n}`,
    ownCreate: 'اپنی آواز بنائیں',

    computerVoices: 'کمپیوٹر کی آوازیں',
    computerHearing: 'کمپیوٹر کا سننا',

    wordTitle: 'ویک ورڈ',
    wordsTitle: 'لفظ',
    wordIs: (word: string) => `”${word}“ پر جواب دیتا ہے۔`,
    wordDefault: (word: string) => `”${word}“ پر جواب دیتا ہے، جیسے پہلے سے آیا تھا۔`,
    wordAbout: 'اپنا لفظ کیریکٹر کے ساتھ آتا ہے۔ ابھی کوئی لفظ نہیں، یہ کیٹلاگ میں مل سکتے ہیں۔',
    wordAboutMany: 'یہ ایک ہی لفظ سنتا ہے: دوسرا آن کریں تو پہلا بند ہو جائے گا۔ بند لفظ اسپیکر کا حافظہ نہیں لیتا۔',
    wordAliceOnly: (word: string) => `صرف ”${word}“`,
    wordListening: 'سن رہا ہے',
    wordOff: 'بند',
    wordTurnOn: 'آن کریں',
    wordTurnOff: 'آف کریں',
    wordFind: 'لفظ تلاش کریں',
    wordRemoveAll: 'تمام الفاظ ہٹائیں',
    wordRemoveAllTitle: 'تمام الفاظ ہٹائیں؟',
    wordRemoveAllText: 'الفاظ اسپیکر سے مٹ جائیں گے اور اس کا حافظہ اور اسٹوریج خالی ہو جائے گی۔ اسپیکر اپنے اصل لفظ پر جواب دے گا۔ الفاظ کیٹلاگ سے واپس لائے جا سکتے ہیں۔',
    wordOpen: 'کیریکٹر چنیں',

    briefTitle: 'آواز اور سننا',
    briefVoice: 'آواز',
    briefHearing: 'سننا',
    briefVoiceAbout: 'کون بولتا ہے، ماڈل، آپ کی اپنی آواز',
    briefHearingAbout: 'پہچان کا ماڈل',

    onbOwnTitle: 'یا آپ کی اپنی آواز',
    onbOwnAbout: 'اسپیکر آپ کی آواز میں جواب دے سکتا ہے: ایک منٹ کا متن بلند پڑھیں، اور ایک منٹ میں آواز تیار ہے۔',
    onbOwnCreate: 'اپنی آواز بنائیں',
    onbOwnOn: 'ہو گیا: اسپیکر اب آپ کی آواز میں بولتا ہے۔',
    onbOwnStationMissed: (problem: string) => `آواز تیار ہے، مگر اسپیکر اس پر نہیں بدلا: ${problem}۔ اسے ”ترتیبات“ ← ”Deevi“ میں بدلیں۔`,
};

export default ur;

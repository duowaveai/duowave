// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'ٹکڑا', other: 'ٹکڑے' });

const ur: PartialTranslation<typeof ru> = {
    reading: 'میٹنگز پڑھ رہا ہے',
    notHere: 'میٹنگز اس کمپیوٹر پر DuoWave ایپ میں ریکارڈ ہوتی ہیں۔',

    recordSection: 'ریکارڈنگ',
    start: 'ریکارڈنگ شروع کریں',
    startSub: 'آپ کا مائیکروفون اور کمپیوٹر کی آواز، یعنی کال میں دوسرے لوگ، ریکارڈ ہوتے ہیں۔ نقل ساتھ ساتھ بنتی جاتی ہے۔',
    startSubMic: 'آپ کا مائیکروفون ریکارڈ ہوتا ہے۔ نقل ساتھ ساتھ بنتی جاتی ہے۔',
    stop: 'روکیں',
    recording: 'ریکارڈ ہو رہا ہے',
    microphone: (name: string) => `مائیکروفون: ${name}`,
    fellBack: 'چنا ہوا مائیکروفون موجود نہیں، خودکار مائیکروفون سن رہا ہے۔',
    withSystem: 'کمپیوٹر کی آواز بھی ریکارڈ ہوتی ہے۔',
    withoutSystem: 'کمپیوٹر کی آواز ریکارڈ نہیں ہوتی، صرف مائیکروفون۔',
    finishing: (left: number) => (left > 0 ? `نقل مکمل ہو رہی ہے: ${left} ${pieces(left)} باقی ہیں۔` : 'میٹنگ محفوظ ہو رہی ہے۔'),
    waitingWords: 'الفاظ یہاں اسی وقت ظاہر ہوں گے جب وہ پہچانے جائیں۔',
    missed: (n: number) => `${n} ${pieces(n)} پہچانے نہیں گئے۔ ان کی آواز ریکارڈنگ میں موجود ہے۔`,
    micStopped: (problem: string) => `مائیکروفون نے سننا بند کر دیا: ${problem}`,
    systemStopped: (problem: string) => `کمپیوٹر کی آواز ریکارڈ ہونا بند ہو گئی: ${problem}`,
    savingFailed: (problem: string) => `ریکارڈنگ ڈسک پر محفوظ نہیں ہو رہی: ${problem}`,
    you: 'آپ',
    others: 'دوسرے',

    settingsSection: 'ریکارڈنگ کا طریقہ',
    systemSound: 'کمپیوٹر کی آواز',
    systemSoundSub: 'Zoom، Meet، Telegram اور دیگر کالوں میں دوسروں کی آوازیں۔ اس کے بغیر صرف آپ کا مائیکروفون ریکارڈ ہوتا ہے۔',
    systemSoundMac: 'Mac اپنی آواز macOS 14.6 سے ریکارڈ کرتا ہے۔ اس Mac پر صرف مائیکروفون ریکارڈ ہوتا ہے۔',
    systemSoundLinux: 'Linux پر کمپیوٹر کی آواز ابھی ریکارڈ نہیں ہوتی۔ صرف مائیکروفون ریکارڈ ہوتا ہے۔',
    systemSoundNo: 'یہ کمپیوٹر اپنی آواز ریکارڈ نہیں کر سکتا۔ صرف مائیکروفون ریکارڈ ہوتا ہے۔',
    systemSoundAsk: 'پہلی بار macOS کمپیوٹر کی آواز ریکارڈ کرنے کی اجازت مانگے گا۔',
    languageTitle: 'میٹنگ کی زبان',
    languageSub: 'جس زبان میں لوگ بولتے ہیں۔ نوٹس بھی اسی میں لکھے جاتے ہیں۔',
    hearingTitle: 'کون پہچانے گا',
    hearingNote: 'آواز کلاؤڈ کو تبھی جاتی ہے جب کلاؤڈ چنا ہو۔',
    micTitle: 'مائیکروفون',

    notesSection: 'نوٹس',
    templateTitle: 'نوٹس کی قسم',
    templateSub: '«سوچ» میٹنگ کو کیسے سجاتی ہے: کیا بحث ہوئی، کیا طے پایا، کون کیا کرے گا۔',
    templates: {
        standard_meeting: 'عام میٹنگ',
        daily_standup: 'روزانہ اسٹینڈ اپ',
        project_sync: 'پروجیکٹ سنک',
        retrospective: 'ریٹرو اسپیکٹو',
        client_call: 'کلائنٹ کال',
    },
    notesAtEnd: 'میٹنگ کے فوراً بعد نوٹس',
    notesAtEndSub: 'ورنہ وہ میٹنگ پر «نوٹس بنائیں» سے بنائے جاتے ہیں۔',
    writer: (model: string) => `«سوچ» نوٹس لکھتی ہے: ${model}۔`,
    writerAny: '«سوچ» نوٹس لکھتی ہے۔',
    writerCloud: 'یہ کلاؤڈ ماڈل ہے: نوٹس کے لیے نقل اسی کو جاتی ہے۔',
    writerNone: '«سوچ» نوٹس لکھتی ہے، مگر وہ ابھی سیٹ اپ نہیں ہے۔',
    openModel: '«ماڈل» کھولیں',

    listSection: 'ریکارڈ شدہ میٹنگز',
    listEmpty: 'ابھی کوئی میٹنگ نہیں۔ جب کال شروع ہو تو ریکارڈنگ شروع کریں۔',
    untitled: (when: string) => `میٹنگ ${when}`,
    minutes: (n: number) => `${n} منٹ`,
    stateCut: 'درمیان میں رک گئی',
    stateRecording: 'ریکارڈ ہو رہی ہے',
    notesChip: 'نوٹس',
    writingChip: 'نوٹس لکھے جا رہے ہیں',
    kept: 'آواز، نقل اور نوٹس اس کمپیوٹر پر، DuoWave کے ڈیٹا فولڈر میں رکھے جاتے ہیں۔',

    back: 'میٹنگز',
    notFound: 'ایسی کوئی میٹنگ نہیں۔',
    cut: 'ریکارڈنگ درمیان میں رک گئی: ایپ ختم ہونے سے پہلے بند ہو گئی۔ آخری محفوظ کردہ مقام تک سب محفوظ ہے۔',
    makeNotes: 'نوٹس بنائیں',
    remakeNotes: 'دوبارہ بنائیں',
    writingNotes: 'نوٹس لکھے جا رہے ہیں…',
    noNotes: 'ابھی کوئی نوٹس نہیں۔',
    notesFailed: (problem: string) => `نوٹس نہ بن سکے: ${problem}`,
    copyNotes: 'کاپی کریں',
    copied: 'کاپی ہو گیا',
    transcript: 'نقل',
    transcriptEmpty: 'میٹنگ میں کوئی لفظ نہیں تھا۔',
    reveal: (mac: boolean) => (mac ? 'Finder میں دکھائیں' : 'فولڈر میں دکھائیں'),
    remove: 'میٹنگ ڈلیٹ کریں',
    removeTitle: 'میٹنگ ڈلیٹ کریں؟',
    removeText: 'آواز، نقل اور نوٹس اس کمپیوٹر سے ڈلیٹ ہو جائیں گے۔ انہیں واپس نہیں لایا جا سکے گا۔',
    removeYes: 'ڈلیٹ کریں',
};

export default ur;

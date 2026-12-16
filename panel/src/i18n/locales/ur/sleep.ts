// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'گفتگو', other: 'گفتگوئیں' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `دستی نیند · ${day}، ${time}`,
    nightAt: (day: string) => `${day} کی رات`,
    running: 'چل رہا ہے…',
    rolledBack: 'واپس کر دیا گیا۔ جو کچھ اس نے کیا تھا، وہ لوٹا دیا گیا۔',
    didNothing: 'کچھ نہیں کیا۔',
    stateDone: 'ہو گیا',
    stateNothing: 'کام کے بغیر',
    stateWaiting: 'انتظار میں',
    stateFailed: 'ناکام',
    orderMerge: (said: string) => `دہرائی ملائی گئی: ${said}`,
    orderClose: (said: string) => `اب ایسا نہیں: ${said}`,
    orderPast: (said: string) => `تاریخ میں چلا گیا: ${said}`,
    orderDate: (said: string) => `’’کل’’ کی جگہ تاریخ: ${said}`,
    orderAlias: (summary: string) => `دوسرا نام: ${summary}`,
    orderImportance: (said: string) => `اہمیت دوبارہ گنی گئی: ${said}`,
    orderRewrite: (said: string) => `دوبارہ لکھا گیا: ${said}`,
    quote: (text: string) => `’’${text}’’`,
    diary: (name: string, day: string) => `ڈائری: ${name} · ${day}`,
    homeSummary: (day: string) => `گھر کا دن کا خلاصہ · ${day}`,

    offTitle: 'غور و فکر بند ہے',
    offAbout:
        'اسے آن کریں، اور رات کو حافظہ دن کی باتوں پر غور کرتا ہے: دہرائیں ملاتا ہے، پرانی باتیں بند کرتا ہے اور دن کا خلاصہ لکھتا ہے۔ صبح یہاں رپورٹ ہوتی ہے، اور کسی بھی تبدیلی کو واپس کیا جا سکتا ہے۔',
    turnOn: 'آن کریں',
    nights: 'راتیں',
    sleeping: 'نیند جاری ہے…',
    runNow: 'نیند ابھی شروع کریں',
    sleepAt: (time: string, owner: string) => `نیند ${time} بجے ${owner} کی گھڑی کے مطابق شروع ہوتی ہے، اگر آن والے حصے کے پاس کام ہو۔`,
    sleepingNow: 'نیند ابھی جاری ہے۔',
    pendingList: (n: number) => `غور و فکر کا انتظار: ${conversations(n)}۔`,
    pickModel: 'حافظے کا ماڈل چنیں',
    reading: 'پڑھ رہا ہے…',
    noNights: 'ابھی کوئی رات نہیں ہوئی۔ باتوں کے بغیر رات بغیر کام کے گزر جاتی ہے۔',
    unfinished: 'ادھورا',

    nightTitle: 'رات',
    rollbackTitle: 'رات واپس کریں؟',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'اس رات جو کچھ کیا گیا، وہ پہلے جیسا لوٹ جائے گا، اور جو پڑھا گیا، اگلی رات دوبارہ پڑھا جائے گا۔'
            : parts.length === 1
              ? `اس رات نیند کے حصے ’’${parts[0]}’’ نے جو کچھ کیا، وہ پہلے جیسا لوٹ جائے گا، اور جو اس نے پڑھا، اگلی رات دوبارہ پڑھا جائے گا۔`
              : `اس رات نیند کے حصوں ${formatList(parts.map((part) => `’’${part}’’`))} نے جو کچھ کیا، وہ پہلے جیسا لوٹ جائے گا، اور جو انہوں نے پڑھا، اگلی رات دوبارہ پڑھا جائے گا۔`,
    rollbackOk: 'واپس کریں',
    undone: 'کالعدم کر دیا گیا',
    undo: 'کالعدم کریں',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `${from} سے`,
    headManual: (day: string) => `دستی نیند، ${day}`,
    headNight: (day: string) => `${day} کی رات`,
    runningSpan: (span: string) => `چل رہا ہے ${span}`,
    attempts: (n: number) => `کوششیں: ${n}`,
    thought: (n: number) => `غور کیا گیا: ${conversations(n)}`,
    rollBackNight: 'رات واپس کریں',
    rolledBackAt: (time: string) =>
        `رات ${time} بجے واپس کر دی گئی۔ جو کچھ اس نے کیا، وہ لوٹا دیا گیا، اور جو پڑھا گیا، اگلی رات دوبارہ پڑھا جائے گا۔`,
    parts: 'نیند کے حصے',
    partsRunning: 'نیند کے حصے ابھی کام کر رہے ہیں…',
    partsSilent: 'نیند کے حصوں نے کچھ نہیں کہا۔',
    orderGroup: (n: number) => `ترتیب · ${n}`,
    lessonsGroup: (n: number) => `کاموں کے سبق · ${n}`,
    lessonsAbout: 'سبق فولڈر کے کاموں میں تب ہی استعمال ہوتا ہے جب اسے قبول کیا جائے۔ مسترد کردہ سبق دوبارہ تجویز نہیں ہوتا۔',
    lessonAccept: 'قبول کریں',
    lessonReject: 'مسترد کریں',
    lessonWaits: 'فیصلے کا انتظار',
    lessonAccepted: 'قبول شدہ',
    lessonRejected: 'مسترد شدہ',
    lessonClosed: 'اب ایسا نہیں',
    lessonNoFolder: 'فولڈر اب نہیں رہا',
    notesGroup: (n: number) => `دن کے خلاصے · ${n}`,
    summaryOrDiary: 'خلاصہ یا ڈائری',
    nextStep: 'نتیجے، کرداروں کے سبق اور کل کے منصوبے غور و فکر کے اگلے مرحلے پر آئیں گے۔',

    cloudTitle: 'کلاؤڈ میں سوچیں؟',
    cloudText: (title: string) => `جن باتوں پر حافظہ غور کرتا ہے، وہ ${title} میں جائیں گی۔ گھر کا ماڈل اس کے بغیر بھی کام کر لیتا ہے۔`,
    cloudOk: 'اجازت دیں',
    brainName: 'جوابات کا ماڈل',
    nowThinking: (title: string, model: string, where: string) => `ابھی سوچ رہا ہے ${title}، ${model}، ${where}`,
    whereCloud: 'کلاؤڈ میں۔ جو سوچا جائے وہ وہیں جاتا ہے۔',
    whereHome: 'گھر میں۔ باہر کچھ نہیں جاتا۔',
    noHomeModel: 'گھر میں کوئی ماڈل نہیں، اس لیے حافظہ انتظار میں ہے۔ فہرست سے کلاؤڈ والا چنیں یا گھر میں ایک شامل کریں۔',
    noBrainModel: '’’ماڈل’’ صفحے پر کوئی ماڈل منتخب نہیں، اس لیے حافظہ انتظار میں ہے۔',
    modelGone: 'یہ ماڈل اب ’’ماڈل’’ صفحے پر نہیں، اس لیے حافظہ انتظار میں ہے۔ کوئی اور چنیں۔',
    modelTitle: 'حافظے کا ماڈل',
    modelAbout:
        'یہ حافظے کے لیے سوچتا ہے: رات کو غور و فکر، پھر باتوں کا جائزہ۔ اسے جوابات کے ماڈل سے الگ چنا جاتا ہے، گھر میں یا کلاؤڈ میں۔',
    addHomeModel: 'گھر کا ماڈل ’’ماڈل’’ صفحے پر شامل کیا جاتا ہے: اس کمپیوٹر پر Ollama یا LM Studio۔',
    optionHome: 'اپنا، گھر میں',
    optionHomeIs: (title: string, model: string) => `اپنا، گھر میں: ${title}، ${model}`,
    optionBrain: 'جوابات جیسا',
    optionBrainIs: (title: string, model: string) => `جوابات جیسا: ${title}، ${model}`,
    optionModel: (title: string, model: string) => `${title}، ${model}`,
    groupHome: 'گھر میں',
    groupCloud: 'کلاؤڈ میں',
    notInBrain: (model: string) => `${model}: یہ ’’ماڈل’’ صفحے پر نہیں`,

    settingsTitle: 'نیند اور غور و فکر',
    waitingHere: 'یہ حافظے کے ماڈل کا انتظار کر رہا ہے۔ اسے اوپر ’’یاد کیسے رکھتا ہے’’ میں چنا جاتا ہے۔',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `حافظے کا ماڈل ${title}، ${model}، ${cloud ? 'کلاؤڈ میں' : 'گھر میں'} سوچتا ہے۔`,
    sleepLabel: 'نیند',
    sleepAbout: (owner: string, zone: string | null) =>
        `رات کو، ${owner} کی گھڑی کے مطابق خاموش گھڑی میں${zone ? ` (${zone})` : ''}، اگر آن والے حصے کے پاس کام ہو۔`,
    sleepTimeLabel: 'نیند کا وقت',
    runNowTitle: 'نیند ابھی',
    runNowAbout: 'رات کا انتظار کیے بغیر نیند شروع کریں۔',
    runShort: 'شروع کریں',
    reflection: 'غور و فکر',
    reflectionDefault: 'پہلے سے بند ہے۔',
    reflectionAbout:
        'رات کو دن کی باتوں پر غور کرتا ہے۔ صبح رپورٹ ’’رات بھر’’ میں ہوتی ہے، کسی بھی تبدیلی کو واپس کیا جا سکتا ہے، اور پوری رات واپس کی جا سکتی ہے۔',
    partOrder: 'ترتیب',
    partOrderAbout:
        'دہرائیں ملاتا ہے، پرانی باتیں بند کرتا ہے، دوسرے نام جوڑتا ہے، ’’کل’’ کو تاریخوں میں بدلتا ہے، گزرے ہوئے کو تاریخ میں لے جاتا ہے اور اہمیت دوبارہ گنتا ہے۔',
    partDay: 'دن کا خلاصہ',
    partDayAbout: 'گھر کے لیے مختصر خلاصہ لکھتا ہے اور بولنے والے کردار کی ڈائری میں اس کی آواز میں اندراج۔',
    workLessons: 'کاموں کے سبق',
    workLessonsDefault: 'پہلے سے بند ہے۔',
    workLessonsAbout:
        'رات کو پڑھتا ہے کہ دن میں کام کے فولڈرز میں کیا ہوا، اور سبق تجویز کرتا ہے: یہاں ٹیسٹ کیسے چلتے ہیں، جال کہاں ہے، آدمی نے کیا ٹھیک کیا۔ صبح انہیں ’’رات بھر’’ میں قبول یا مسترد کیا جاتا ہے۔',
    senseLessons: 'Sense سیکھ رہا ہے',
    senseLessonsDefault: 'پہلے سے بند ہے۔',
    senseLessonsAbout:
        'رات کو واقعات کی لاگ میں دیکھتا ہے کہ آپ نے Sense اور گفتگو کی کھڑکی کہاں ٹھیک کیں، اور مثالیں اور حدوں کی تبدیلیاں تجویز کرتا ہے۔ انہیں ترتیبات ← Sense میں قبول کیا جاتا ہے۔',
    senseGroup: (n: number) => `Sense سیکھ رہا ہے · ${n}`,
    senseAbout: 'جو ملا ہے وہ تب ہی استعمال ہوتا ہے جب اسے ترتیبات ← Sense میں قبول کیا جائے (یا وہاں ’’خود سے لگائیں’’ آن ہو)۔',
    senseStates: {
        proposed: 'فیصلے کا انتظار',
        applied: 'استعمال میں',
        rejected: 'مسترد شدہ',
        removed: 'ہٹا دیا گیا',
        reset: 'پہلے جیسا کر دیا گیا',
        rolled_back: 'واپس کر دیا گیا',
        gone: 'اب محفوظ نہیں',
    },
    senseWindow: 'کھڑکی',
    nextStepShort: 'نتیجے، کرداروں کے سبق اور کل کے منصوبے اگلے مرحلے پر آئیں گے۔',
};

export default words;

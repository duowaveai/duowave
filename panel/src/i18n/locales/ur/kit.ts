// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'ایک' : n} ${plural(n, { one: 'کام', other: 'کام' })} آپ کا انتظار`;
const waits = (n: number) => plural(n, { one: 'کر رہا ہے', other: 'کر رہے ہیں' });
const runs = (n: number) => plural(n, { one: 'چل رہا ہے', other: 'چل رہے ہیں' });

const words: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waits(waiting)}`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'ایک' : running) : things(running)} ${runs(running)}`);
        return parts.length ? `${name}۔ ${parts.join('، ')}۔ فوری ترتیبات` : `${name}۔ فوری ترتیبات`;
    },
    waitingWord: (n: number) => `${waits(n)} آپ کا انتظار`,
    runningWords: (n: number) => `${n} کام ${runs(n)}`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'مزید',
    foldChanged: (n: number) => `بدلے گئے: ${n}`,
    backTo: (label: string) => `واپس: ${label}`,
    close: 'بند کریں',
    more: 'مزید',
    page: {
        title: 'کِٹ',
        lead: 'ہر حصہ «One DuoWave interface» کینوس کے بورڈز سے لیا گیا ہے۔ ان سے ملائیں۔',
        buttons: 'بٹن',
        dark: 'محفوظ کریں',
        plain: 'منسوخ کریں',
        outline: 'ترتیب دیں',
        danger: 'منقطع کریں',
        busy: 'محفوظ ہو رہا ہے',
        switches: 'سوئچ اور انتخاب',
        rows: 'قطاریں',
        rowTitle: 'سماعت',
        rowSub: 'اس کمپیوٹر پر گفتار پہچانتا ہے',
        rowSub__mac: 'اس Mac پر گفتار پہچانتا ہے',
        works: 'چل رہا ہے',
        toggleTitle: 'کمپیوٹر کو جگا رکھیں',
        toggleSub: 'ایجنٹ آپ کے غیر موجود ہونے پر اپنے کام مکمل کرتا ہے۔ اسکرین بند ہو سکتی ہے۔',
        fields: 'فیلڈز',
        fieldLabel: 'پیغام کی دستخط',
        search: 'کنکشن تلاش کریں',
        cards: 'کارڈز',
        cardTitle: 'Linux 6.18 کی خبریں',
        cardSub: 'ایجنٹ ذرائع پڑھ رہا ہے: 6 میں سے 4',
        stop: 'روکیں',
        progress: 'ذرائع پڑھے گئے',
        board: 'پروجیکٹس بورڈ',
        boardPlan: [
            { text: 'صبح کی سیدھی پروازیں تلاش کریں', state: 'done' as const },
            { text: 'سمندر کے کنارے ایک پرسکون ہوٹل', state: 'working' as const },
            { text: 'پہلی شام کے لیے میز', state: 'pending' as const },
            { text: 'بک کریں اور ادائیگی کریں', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'لینا',
        windows: 'ونڈوز',
        openWindow: 'ونڈو کھولیں',
        openConfirm: 'پوچھیں',
        windowTitle: 'Telegram',
        windowAbout: 'منسلک',
        innerTitle: 'کہاں لکھیں',
        innerOpen: 'ونڈو سے ونڈو کھولیں',
        confirmTitle: 'Telegram منقطع کریں؟',
        confirmText: 'DuoWave آپ کو لکھنا اور وہاں سے کام لینا بند کر دے گا۔ آپ اسے کسی بھی وقت دوبارہ منسلک کر سکتے ہیں۔',
        chips: ['عام', 'مختصر', 'مزید تفصیل', 'مزاحیہ', 'سخت'],
        segments: ['ڈیسک', 'فہرست', 'کیٹلاگ'],
        filters: ['سب', 'ڈیسک پر', 'آپ کے بنائے'],
        chip: 'ویجیٹ',
    },
};

export default words;

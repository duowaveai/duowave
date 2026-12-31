// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const ur: PartialTranslation<typeof ru> = {
    title: 'AI سے پوچھیں',
    aboutStation: 'وہی ماڈل اور وہی اوزار جو اسپیکر کے ہیں، بس اسپیکر کے بغیر۔',
    aboutComputer: 'وہی گفتگو جو آواز سے ہوتی ہے، بس متن میں اور تمام جڑے ہوئے سرورز کے ساتھ۔',
    metaModel: 'ماڈل',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP کے اوزار: ${tools}`,
    unreachable: 'DuoWave جواب نہیں دے رہا۔ دوبارہ کوشش کریں۔',
    questionLabel: 'سوال',
    placeholder: 'مثلاً: آج Todoist میں ہمارے پاس کیا ہے؟',
    ask: 'پوچھیں',
    restart: 'شروع سے',
    introStation:
        'وہ پوچھیں جو آپ اسپیکر سے پوچھتے: ماڈل الفاظ میں جواب دیتا ہے اور، اگر ضرورت ہو، جڑے ہوئے سرورز کے اوزار چلاتا ہے۔ اسپیکر کو دی گئی کمانڈز یہاں نہیں چلتیں۔',
    introComputer:
        'وہ پوچھیں جو آپ آواز سے پوچھتے: ماڈل الفاظ میں جواب دیتا ہے اور، اگر ضرورت ہو، جڑے ہوئے سرورز کے اوزار چلاتا ہے۔ یہ وہی گفتگو ہے جو ”کہیں“ بٹن والی ہے۔',
    firstWord: (seconds: string) => `پہلا لفظ ${seconds} سیکنڈ میں`,
    outsideText: 'انٹرنیٹ سے متن',
    waitingServer: 'سرور کے جواب کا انتظار',

    sheet: {
        allow: 'اجازت دیں',
        decline: 'انکار کریں',
        open: 'کھولیں',
        keep: 'دستاویزات میں محفوظ کریں',
        details: 'تفصیلات',
        fewer: 'تفصیلات چھپائیں',
        always: 'ہمیشہ اجازت',
        alwaysNote: 'ایسا قدم دوبارہ نہیں پوچھے گا۔',
        savedHere: 'اس کمپیوٹر پر محفوظ ہوا',
        savedHere__mac: 'اس Mac پر محفوظ ہوا',
        allowed: 'اجازت دی گئی',
        declined: 'انکار ہوا',
        failed: 'نہ ہو سکا',
        noAnswer: 'جواب نہیں آیا',
        later: 'ابھی نہیں',
        putOff: 'ملتوی کر دیا',
        unfold: (head: string) => `کھولیں: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'اس کی اجازت گھر پر، DuoWave کی ونڈو میں دی جا سکتی ہے۔',
        tapOnly: 'صرف ٹیپ سے',
        working: 'جواب بھیج رہا ہے…',
    },
};

export default ur;

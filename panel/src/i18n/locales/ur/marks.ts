// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'نشان لگائیں',
    ready: 'ہو گیا',
    title: 'نشانات',
    startOn: (title) => `“${title}” میں نشان لگائیں`,
    empty: 'فائل میں جگہ دکھائیں اور لکھیں کہ وہاں کیا کرنا ہے۔ نشانات یہاں جمع ہوں گے۔',
    none: 'کوئی نشان نہیں۔',
    waiting: 'ابھی نہیں بھیجے گئے',
    sent: 'بھیجے گئے',
    count: (count) => `${count} ${plural(count, { one: 'نشان', other: 'نشان' })}`,
    inFiles: (count) => `${count} ${plural(count, { one: 'فائل', other: 'فائلوں' })} میں`,
    send: 'بھیجیں',
    sendAll: 'سب بھیجیں',
    toList: 'فہرست میں ڈالیں',
    drop: (n) => `نشان ${n} ہٹائیں`,
    more: (count) => `${count} مزید`,

    // The place.
    mark: (n, words) => (words ? `نشان ${n}: ${words}` : `نشان ${n}`),
    fresh: 'نیا نشان',
    page: (page) => `صفحہ ${page}`,
    cell: (cell) => `خانہ ${cell}`,
    cells: (from, to) => `خانے ${from}–${to}`,
    part: 'صفحے کا ایک حصہ',
    whole: 'پوری فائل',
    all: 'پوری',
    answerOf: (n) => `سوال ${n} کا جواب`,
    secondOrWhole: 'یہ سیکنڈ یا پوری فائل',
    unpick: 'جگہ ہٹائیں',

    // The line.
    show: {
        picture: 'تصویر میں جگہ پر ٹیپ کریں',
        first: 'صفحے پر جگہ پر ٹیپ کریں',
        pdf: 'صفحے پر جگہ پر ٹیپ کریں',
        page: 'صفحے پر جگہ پر ٹیپ کریں',
        text: 'الفاظ یا پیراگراف چنیں',
        markdown: 'الفاظ یا پیراگراف چنیں',
        document: 'الفاظ یا پیراگراف چنیں',
        message: 'الفاظ یا پیراگراف چنیں',
        table: 'خانے پر ٹیپ کریں',
        film: 'فریم پر ٹیپ کریں یا لکھیں',
        sound: 'ٹریک پر کھینچیں',
    },
    here: 'یہاں کیا بدلنا ہے؟',
    toWhole: 'پوری فائل کے ساتھ کیا کرنا ہے؟',
    change: 'نشان بدلیں',
    answer: 'آپ کا جواب',
    noRoom: {
        many: 'ایک بار میں 50 سے زیادہ نشان نہیں جاتے۔ یہ بھیجیں اور نئی فہرست شروع کریں۔',
        long: 'ایک نشان کے لیے بہت لمبا ہے، 1000 حروف تک آتے ہیں۔',
        all: 'نشانات میں پہلے ہی بہت زیادہ متن ہے۔ یہ بھیجیں اور نئی فہرست شروع کریں۔',
    },

    // The track of a film or a sound.
    play: 'چلائیں',
    pause: 'روکیں',
    track: 'وقت',

    // The task that makes them.
    doing: 'تبدیلیاں ہو رہی ہیں',

    // What became of it.
    states: { wait: 'انتظار میں', done: 'ہو گیا', asks: 'جواب چاہیے', left: 'نہیں ہوا', said: 'جواب چیٹ میں ہے' },
    was: 'پہلے',
    became: 'بعد میں',
    compare: 'ورژنز کا موازنہ کریں',
};

export default words;

// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const ur: PartialTranslation<typeof ru> = {
    whoAnswers: 'کون جواب دیتا ہے',
    pillOwn: 'اپنا',
    pillOwnYandex: 'اپنا + اسپیکر',
    pillYandex: 'اسپیکر',
    pillYandexOwn: 'اسپیکر + اپنا',
    pillOff: 'بند',
    noteOwn: 'صرف ہمارا کوڈ جواب دیتا ہے',
    noteOwnYandex: 'پہلے ہمارا، جو نہ جانے وہ اسپیکر سنبھال لیتا ہے',
    noteYandex: 'پورا کام اسپیکر کو سونپ دیا جاتا ہے',
    noteOff: 'کوئی نہیں: درخواست ”ابھی دستیاب نہیں“ میں جائے گی',
    musicOwn: 'صرف آپ کا فولڈر ”موسیقی“ اور موسیقی کی ایپس',
    musicOwnYandex: 'پہلے آپ کا فولڈر ”موسیقی“، جو اس میں نہ ہو وہ اسپیکر چلاتا ہے',
    musicFolder: 'فولڈر ”موسیقی“',
    musicEmpty: 'ابھی خالی ہے۔ اپنے گانے یہاں رکھیں',
    musicAlso: {
        mac: (name: string) => `Mac ”${name}“ کا فولڈر ”موسیقی“ بھی چلتا ہے`,
        computer: (name: string) => `کمپیوٹر ”${name}“ کا فولڈر ”موسیقی“ بھی چلتا ہے`,
    },
    waitingGateway: 'ہب کا انتظار ہے…',
    search: 'تلاش',
    searchLabel: 'صلاحیتوں میں تلاش',
    changeSuffix: '، بدلیں',
    served: (mine: number, yandex: number) => `ہم نے ${mine}، اسپیکر نے ${yandex}`,
    noRequests: 'ابھی کوئی درخواست نہیں',
    noOwnImplementation: 'اپنی کوئیimplementation نہیں',
    nothingFound: 'کچھ نہیں ملا۔',
    relayNote: 'ابھی موڈ ”اسپیکر“ ہے: یہ ”اسپیکر + آپ کا AI“ اور ”آپ کا AI“ میں کام کرے گا۔ ',
    ownNote: 'ابھی موڈ ”آپ کا AI“ ہے: ”اسپیکر“ کے مراحل چھوڑ دیے جاتے ہیں، اور ”اسپیکر + آپ کا AI“ میں ویسے ہی کام کرتے ہیں۔ ',
    mayEditNote: 'جو جواب دے اسے چننے کے لیے قطار پر ٹیپ کریں۔ انتخاب فوراً لاگو ہوتا ہے، دوبارہ شروع کیے بغیر۔ ',
    adminOnlyNote: 'صرف مالک ہی چن سکتا ہے کہ کون جواب دے۔ ',
    envDefault: 'نئی ڈیٹابیس کے لیے .env میں ROUTES ہی ڈیفالٹ رہتا ہے۔',
    envChanged: ' ابھی پینل کی تبدیلیاں لاگو ہیں۔ ',
    envIsDefault: ' ابھی ڈیفالٹ لاگو ہے۔ ',
    count: (n: number) => `${n} ${plural(n, { one: 'صلاحیت', other: 'صلاحیتیں' })}۔`,
    sheetLabel: (title: string) => `کون جواب دیتا ہے: ${title}`,
    close: 'بند کریں',
    withoutYandexInOwn: '”آپ کا AI“ میں اسپیکر جواب نہیں دیتا۔',
    willBecome: (to: string, from: string) => `”${from}“ کی جگہ ”${to}“ ہو جائے گا`,
    applying: 'لاگو ہو رہا ہے…',
    apply: 'لاگو کریں',
    cancel: 'منسوخ کریں',
    adminOnly: 'صرف مالک ہی چن سکتا ہے کہ کون جواب دے۔',
};

export default ur;

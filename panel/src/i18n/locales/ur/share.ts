// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const ur: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'ایپ کے لنکس ایڈمن ہی اجازت دیتا ہے',
    cannotAsk: 'پینل پوچھ نہیں سکتا',
    badSender: 'from: person یا app/<id>',
    cannotShare: 'پینل ”شیئر“ نہیں دکھا سکتا',
    fileNotHouse: 'فائل گھر کے فولڈرز میں پتہ ہونا چاہیے: files/…',
    nothingToSend: 'بھیجنے کو کچھ نہیں: پتہ یا متن چاہیے',
    cannotRecord: 'پینل ریکارڈ نہیں کر سکتا',
    folderNotHouse: 'فولڈر گھر کے فولڈرز میں پتہ ہونا چاہیے: files/…',
    recordCancelled: 'ریکارڈنگ منسوخ ہو گئی',
    recordBusy: 'ریکارڈنگ پہلے سے جاری ہے',
    draftNoShare: 'ڈرافٹ بھیجتا نہیں',
    draftNoFolder: 'ڈرافٹ کا اپنا فولڈر نہیں ہوتا',
    draftSettings: 'ڈرافٹ کی ترتیبات ورکشاپ میں بدلی جاتی ہیں',
    settingsAdminOnly: 'ایپ کی ترتیبات ایڈمن بدلتا ہے',
    title: 'شیئر کریں',
    textOnly: 'متن',
    fileNotReady: (why: string) => `فائل تیار نہیں: ${why}`,
    menuFailed: (why: string) => `مینیو نہیں کھلا: ${why}`,
    savedToVideos: (name: string) => `”ویڈیوز“ میں محفوظ ہوگیا: ${name}`,
    downloaded: 'ڈاؤن لوڈ ہوگیا',
    textCopied: 'متن کاپی ہوگیا',
    copyRefused: 'براؤزر نے کاپی نہیں ہونے دیا۔ متن منتخب کریں اور خود کاپی کریں۔',
    pageOpened: (title: string, fromApp: boolean) =>
        `”${title}“ کا صفحہ نئے ٹیب میں کھل گیا: وہاں فائل منتخب کریں ${fromApp ? '”ویڈیوز“ یا ڈاؤن لوڈز سے' : 'اپنے فولڈر سے'}۔`,
    sent: (title: string) => `بھیج دیا: ${title}`,
    done: 'ہوگیا',
    sendMenu: 'بھیجیں…',
    saveToVideos: '”ویڈیوز“ میں محفوظ کریں',
    download: 'ڈاؤن لوڈ کریں',
    copyText: 'متن کاپی کریں',
    sending: 'بھیج رہا ہے…',
    gatewaySendsTitle: 'DuoWave بھیجے گا',
    pagesTitle: 'پلیٹفارمز، فائل خود اپ لوڈ کریں',
    send: 'بھیجیں',
    openPage: 'کھولیں',
    recordTitle: 'اپنی آواز میں ریکارڈ کریں',
    upTo: (seconds: number) => `${seconds} سیکنڈ تک`,
    saving: 'محفوظ ہو رہا ہے…',
    record: 'ریکارڈ کریں',
    stop: (seconds: number) => `روکیں · ${seconds} سیکنڈ`,
    cancel: 'منسوخ کریں',
    micToApp: 'مائیکروفون پینل کھولتا ہے، ایپ کی ونڈو اسے کبھی نہیں پاتی۔ ریکارڈنگ ایپ کے فولڈر میں جاتی ہے۔',
    intoFolder: (name: string) => `ریکارڈنگ ”${name}“ میں جائے گی۔`,
    asks: (title: string) => `”${title}“ مانگ رہی ہے`,
    once: 'ایک بار جواب دیں، پھر کوئی سوال نہیں۔ اسے ایپ کے ”لنکس“ میں بدل سکتے ہیں۔',
    allowAll: 'سب اجازت دیں',
    notNow: 'ابھی نہیں',
    leavesHouseShort: 'گھر سے باہر جاتا ہے',
};

export default ur;

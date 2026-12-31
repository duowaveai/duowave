// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'تمام ڈیوائسز پر ایک ساتھ لاگو',
    asleep: { mac: 'Mac کے جاگنے پر لاگو ہوگا', computer: 'کمپیوٹر کے جاگنے پر لاگو ہوگا' },
    screens: 'آپ کی تمام اسکرینوں پر لاگو',
    each: 'ہر ڈیوائس پر الگ',
    own: {
        mac: 'صرف اس Mac پر لاگو',
        computer: 'صرف اس کمپیوٹر پر لاگو',
        speaker: 'صرف اس اسپیکر پر لاگو',
        phone: 'صرف اس فون پر لاگو',
        browser: 'صرف اس براؤزر میں لاگو',
    },
    far: {
        mac: 'صرف اُسی Mac پر بدلا جا سکتا ہے',
        computer: 'صرف اُسی کمپیوٹر پر بدلا جا سکتا ہے',
        phone: 'صرف اُسی فون پر بدلا جا سکتا ہے',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'کیا بدلے گا',
    when: 'کب',
    who: 'کون بدل سکتا ہے',
    kept: 'کہاں رکھا جاتا ہے',
    whatOnly: (name: string) => `صرف ${name}`,
    whatBrowser: 'صرف یہ براؤزر',
    whatScreens: 'آپ کی تمام اسکرینیں۔ گھر کے دوسرے لوگوں کی اپنی ہیں',
    whatEach: 'وہ ڈیوائس جس کا صفحہ آپ کھولیں',
    whenOnce: 'فوراً',
    whenAwake: 'فوراً۔ اگر ڈیوائس سو رہی ہو تو اس کے جاگنے پر',
    whenWakes: { mac: 'Mac کے جاگنے پر۔ تب تک ہب آپ کا انتخاب یاد رکھے گا', computer: 'کمپیوٹر کے جاگنے پر۔ تب تک ہب آپ کا انتخاب یاد رکھے گا' },
    whoOwner: 'مالک، کسی بھی ڈیوائس سے',
    whoYou: 'آپ، کسی بھی ڈیوائس سے',
    whoHere: {
        mac: 'آپ، اُسی Mac پر',
        computer: 'آپ، اُسی کمپیوٹر پر',
        phone: 'آپ، اُسی فون پر',
        browser: 'آپ، اُسی براؤزر میں',
    },
    whoEach: 'اپنے کمپیوٹر اور فون کے لیے آپ، اسپیکر کے لیے مالک',
    keptHub: 'ہب پر',
    keptHubOn: (name: string) => `ہب پر، ابھی یہ ${name} ہے`,
    keptHere: {
        mac: 'اس Mac پر',
        computer: 'اس کمپیوٹر پر',
        phone: 'اس فون پر',
        browser: 'اس براؤزر میں',
    },
    keptFar: {
        mac: 'اُسی Mac پر',
        computer: 'اُسی کمپیوٹر پر',
        phone: 'اُسی فون پر',
    },
    keptEach: 'خود ڈیوائس پر، اسپیکر کی صورت میں ہب پر',

    // The list of the settings
    groupAll: 'تمام ڈیوائسز کے لیے مشترک',
    groupDevices: 'ڈیوائسز',
    add: 'شامل کریں',
    // The search: an app that keeps settings of its own
    apps: 'ایپس',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'ہب',
    lines: {
        here: {
            mac: 'یہ Mac',
            computer: 'یہ کمپیوٹر',
            speaker: 'یہ اسپیکر',
            phone: 'یہ فون',
        },
        hereHub: { mac: 'یہ Mac، ہب', computer: 'یہ کمپیوٹر، ہب' },
        hereHelps: { mac: 'یہ Mac، ہب کی مدد کرتا ہے', computer: 'یہ کمپیوٹر، ہب کی مدد کرتا ہے' },
        farHub: 'ہب، ترتیبات رکھتا ہے',
        farHelps: 'Turbo، ہب کی مدد کرتا ہے',
        farPhone: 'چیٹ، آواز اور ترتیبات',
        hears: 'سنتا ہے اور جواب دیتا ہے',
        relay: 'کسی بھی نیٹ ورک سے پینل کھولتا ہے',
    },
    // The dot of a device that sleeps or does not answer
    away: 'آف لائن',
    online: 'آن لائن',
};

export default words;

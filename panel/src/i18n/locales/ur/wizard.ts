// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const ur: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `${name} انسٹال کریں`,
    lead: 'میں سب کچھ خود انسٹال کروں گا اور آپ کو بتاؤں گا جب آپ اسے بلا سکیں۔',
    what: 'کیا انسٹال ہوگا',
    rights: 'سب کو ایک ساتھ اجازت دیں',
    cancel: 'ابھی نہیں',
    start: 'سب انسٹال کریں',
    close: 'بند کریں',
    hide: 'چھپائیں',
    retry: 'دوبارہ کوشش کریں',
    open: 'کھولیں',
    later: 'ایپ کے کارڈ سے جاری رکھیں — وزرڈ دکھائے گا کہ کہاں رکا تھا۔',
    resume: 'انسٹالیشن جاری رکھیں',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} گھر میں جواب دے گا`,
    stepVoice: 'کمپیوٹر پر آواز',
    stepApp: (name: string) => `${name} شروع ہو رہا ہے`,


    sayWord: (word: string) => `کہیں: “${word}، کیا حال ہے؟”`,
    sayPhrase: (word: string, phrase: string) => `کہیں: “${word}، ${phrase}”`,
    vpnPhrase: 'VPN آن کریں',
    readyApp: (name: string) => `ہوگیا: ${name} چل رہا ہے`,
    settling: (name: string) => `${name} ابھی ترتیب پکڑ رہا ہے`,
    settlingModel: (name: string, percent: number) => `${name} ترتیب پکڑ رہا ہے · ماڈل ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} ترتیب پکڑ رہا ہے · آواز ${percent} %`,
    settlingStalled: (name: string) => `${name} ترتیب پکڑ رہا ہے · ڈاؤن لوڈ رک گیا — دوبارہ کوشش جاری ہے`,
    settlingAway: (name: string) => `${name} ترتیب پکڑ رہا ہے · کمپیوٹر کا انتظار ہے`,
    settlingFailed: (name: string) => `${name}: آواز انسٹال نہیں ہوئی`,
    settlingTitle: (name: string) => `${name} ترتیب پکڑ رہا ہے`,
    settlingAbout: 'کیریکٹر اور اس کا ویک ورڈ تیار ہیں۔ آواز کمپیوٹر پر انسٹال ہو رہی ہے — اس وقت تک پرانی آواز جواب دیتی ہے، نئی خود آن ہو جائے گی۔',
    settlingModelRow: 'آواز کا ماڈل',
    settlingModelWait: 'ڈاؤن لوڈ کی تیاری جاری ہے',
    settlingModelDone: 'انسٹال ہوگیا',
    settlingAwayLong: 'کمپیوٹر آف لائن ہے — واپس آتے ہی جاری رہے گا',
    settlingVoiceRow: 'کیریکٹر کی آواز',
    settlingVoiceOn: 'آن ہو رہی ہے',
    settlingVoiceLater: 'ماڈل کے بعد',
    settlingDrop: 'دیکھنا چھوڑیں',
    settlingNothingToRetry: 'دوبارہ کوشش کے لیے کچھ نہیں: آواز اب ماڈل کا انتظار نہیں کر رہی۔',
    pillWaits: (name: string) => `${name} — اسپیکر کا انتظار`,
    pillPreparing: (name: string) => `${name} — اسپیکر پر تیاری جاری`,
    pillBlocked: (name: string) => `${name}: اسپیکر اپنا سیٹ ڈاؤن لوڈ نہیں کر سکتا`,
    blockedTitle: (name: string) => `${name} ابھی انسٹال نہیں ہوا`,
    blockedText: (why: string) => `اسپیکر یہ کیریکٹر والا سیٹ ڈاؤن لوڈ نہیں کر سکتا۔ میں ہر دو منٹ میں دوبارہ کوشش کرتا ہوں۔ وجہ: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'فیڈ جواب نہیں دیتی',
    blockedDrop: 'انسٹال نہ کریں',
    blockedKeep: 'انتظار کریں',
    pillGoing: (name: string, percent: number) => `${name} انسٹال ہو رہا ہے، ${percent}%`,
    pillMany: (count: number, percent: number) => `${count} ${plural(count, { one: 'ایپ انسٹال ہو رہی ہے', other: 'ایپس انسٹال ہو رہی ہیں' })}، ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `ہوگیا: ${name}`,
    engineSection: 'آواز کا ماڈل',
    engineOnReady: (engine: string) => `${engine} پر آواز — پہلے ہی انسٹال ہے`,
    engineOther: 'کوئی اور چنیں',
    engineReady: 'کمپیوٹر پر پہلے ہی موجود ہے',
    engineLoading: (percent: number) => `ڈاؤن لوڈ جاری · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `${gb} GB ڈاؤن لوڈ ہوگا · RAM تقریباً ${ram} GB`,
    engineWay: { snapshot: 'اس کے لیے آواز پہلے سے تیار ہے', reference: 'آواز نمونے سے تیار کرتا ہے', none: '' },
    engineNoRoom: (need: string, free: string) => `جگہ نہیں: ${need} GB چاہیے، ${free} GB خالی ہے`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `کمپیوٹر پر ${free} GB خالی ہے: ${names.join(' اور ')} کی جگہ نہیں۔ ${fit} ${size ? `آ جاتا ہے — ${size} GB` : 'پہلے ہی انسٹال ہے'}۔`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `کمپیوٹر پر ${free} GB خالی ہے۔ سب سے چھوٹے ماڈل، ${smallest}، کو ${need} GB چاہیے۔ ${more} GB اور خالی کریں۔`,
    ramShort: (need: string, free: string) => `RAM کم ہے: آواز کو تقریباً ${need} GB چاہیے، ${free} GB خالی ہے — ایک دم پھنس سکتی ہے۔`,
    turboAway: (computer: string) => `کمپیوٹر “${computer}” آف لائن ہے — آواز انسٹال ہوگی جب یہ جاگے۔ آپ کی پسند محفوظ رہے گی۔`,
    stepModel: (engine: string, computer: string) => `“${computer}” پر ${engine} ماڈل`,
    stepVoiceOn: (name: string, computer: string) => `“${computer}” پر ${name} کی آواز`,
    doneTitle: 'ہوگیا',
    alice: 'اسپیکر',
};

export default ur;

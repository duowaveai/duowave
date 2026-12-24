// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'مزید',
    moreCount: (n: number) => `${n} مزید`,
    moreApps: 'مزید ایپس',
    fold: 'کم دکھائیں',
    pageComes: 'ایپ لوڈ ہو رہی ہے',
    pageAway: 'ہب جواب نہیں دے رہا۔ اس کے واپس آنے پر صفحہ کھل جائے گا۔',
    title: 'مینو میں ایپس',
    setup: 'پہلو میں اور نیچے کیا دکھایا جائے',
    tune: 'ترتیب دیں',
    side: 'پہلو میں',
    dock: 'نیچے',
    inSide: (app: string) => `${app}، پہلو میں`,
    inDock: (app: string) => `${app}، نیچے`,
    drag: 'ترتیب بدلنے کے لیے گھسیٹیں',
    move: (app: string) => `${app}: اوپر اور نیچے کے تیروں سے جگہ بدلیں`,
    moved: (app: string, at: number, of: number) => `${app}: ${of} میں سے ${at} نمبر پر`,
    under: '“مزید” میں',
    sideNote: 'چھ سے زیادہ ایپس ہوں تو پہلی پانچ نظر آتی ہیں، باقی کھولنے پر نظر آتی ہیں۔',
    dockNote: (n: number) => `اس اسکرین پر نیچے ${n} ایپس آتی ہیں۔ زیادہ منتخب کریں تو آخری بٹن “مزید” بن جاتا ہے۔`,
    dockEverywhere: 'کمپیوٹر پر چار اور فون پر دو ایپس آتی ہیں۔ باقی “مزید” میں چلی جاتی ہیں۔',
    appsCome: 'ایپس لوڈ ہو رہی ہیں',
    away: 'ہب جواب نہیں دے رہا۔ اس کے واپس آنے پر آپ مینو ترتیب دے سکیں گے۔',
    none: 'جن ایپس کا اپنا صفحہ ہے، وہ یہاں نظر آئیں گی۔',
    newApps: 'نئی ایپس',
    after: 'انسٹال کے بعد ایپ رکھیں',
    afterAbout: 'صرف وہ ایپس جن کا اپنا صفحہ ہے',
    afterAsks: 'جہاں ایپ کہے',
    afterSide: 'پہلو میں',
    afterNone: 'کہیں نہیں',
    where: 'کہاں دکھائیں',
    whereSide: 'پہلو کی فہرست میں',
    whereDock: 'نیچے',
    whole: 'مینو کی تمام ایپس',
    news: (n: number) => `${n} ${plural(n, { one: 'نیا', other: 'نئے' })}`,
    hasNews: 'کچھ نیا ہے',
    showNews: 'تعداد دکھائیں',
    showNewsAbout: 'ایپ میں کتنا نیا ہے',
    newsOf: (app: string) => `${app}، نئی چیزوں کی تعداد`,
};

export default words;

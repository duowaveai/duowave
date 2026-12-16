// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const words: PartialTranslation<typeof ru> = {
    pressureNormal: 'حافظہ کافی ہے',
    pressureWarn: 'حافظہ کم ہے',
    pressureCritical: 'حافظہ بہت کم ہے',
    segSystem: 'سسٹم اور اسپیکر',
    segGateway: 'DuoWave',
    segPlugins: 'ایپس',
    segFree: 'خالی',
    title: 'اسپیکر کے وسائل',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `ایپس کو ${budget} MB حافظہ ملتا ہے۔ ایپ اپنا حصہ صرف تب لیتی ہے جب وہ لوڈ ہو۔ غیر استعمال والی ایپس اَن لوڈ ہو کر حافظہ خالی کر دیتی ہیں۔ سسٹم اور اسپیکر کے لیے ${reserve} MB ریزرو رکھے جاتے ہیں۔`,
    actionWarn: ' جب حافظہ بہت کم ہو تو ایپس بند نہیں ہوتیں، پینل صرف خبردار کرتا ہے۔',
    actionOff: ' جب حافظہ بہت کم ہو تو لوڈ ہوئی ایپس میں آخری آن کی گئی ایپ خود بند ہو جاتی ہے۔',
    disk: (free: number, packages: number, reserve: number) =>
        `اسٹوریج: ${free} MB خالی، ایپس ${packages} MB لیتی ہیں، اور ${reserve} MB مزید DuoWave اپ ڈیٹ کے لیے رکھے گئے ہیں۔`,
    pictures: (used: string, limit: string | null) => `ایپس کی تصاویر: ${used} MB${limit ? ` از ${limit}` : ''}۔`,
    lineMemory: (used: string, budget: number) => `حافظہ ${used} از ${budget} MB`,
    lineBudget: (budget: number) => `حافظے کا بجٹ ${budget} MB`,
    lineCalls: (n: number) => `کالز ${n}`,
    lineErrors: (n: number) => `خرابیاں ${n}`,
};

export default words;

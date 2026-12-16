// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const ur: PartialTranslation<typeof ru> = {
    save: 'محفوظ کریں',
    cancel: 'منسوخ کریں',
    close: 'بند کریں',
    delete: 'حذف کریں',
    remove: 'ہٹائیں',
    add: 'شامل کریں',
    edit: 'تبدیل کریں',
    retry: 'دوبارہ کوشش کریں',
    back: 'واپس',
    next: 'اگلا',
    done: 'ہو گیا',
    yes: 'ہاں',
    no: 'نہیں',
    ok: 'ٹھیک ہے',
    on: 'چالو',
    off: 'بند',
    enable: 'چالو کریں',
    disable: 'بند کریں',
    loading: 'لوڈ ہو رہا ہے…',
    wait: 'ایک لمحہ…',
    saved: 'محفوظ ہو گیا',
    error: 'خرابی',
    errorCode: (status: number) => `خرابی ${status}`,
    gatewayUnavailable: 'ہب تک رسائی نہیں ہو سکی — براہ کرم دوبارہ کوشش کریں۔',
    notFromGateway: 'یہ فائل ہب سے نہیں ہے',
    stationAnswersAgain: 'اسپیکر دوبارہ جواب دے رہا ہے — براہ کرم دوبارہ کوشش کریں۔',
    more: 'مزید',
    show: 'دکھائیں',
    hide: 'چھپائیں',
    open: 'کھولیں',
    copy: 'کاپی کریں',
    copied: 'کاپی ہو گئی',
    search: 'تلاش کریں',
    nothingFound: 'کچھ نہیں ملا',
    language: 'زبان',
    minutes: (n: number) => `${n} ${plural(n, { one: 'منٹ', other: 'منٹ' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'سیکنڈ', other: 'سیکنڈ' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'گھنٹہ', other: 'گھنٹے' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'دن', other: 'دن' })}`,
};

export default ur;

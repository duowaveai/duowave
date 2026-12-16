// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const hi: PartialTranslation<typeof ru> = {
    save: 'सेव करें',
    cancel: 'रद्द करें',
    close: 'बंद करें',
    delete: 'डिलीट करें',
    remove: 'हटाएँ',
    add: 'जोड़ें',
    edit: 'बदलें',
    retry: 'फिर से कोशिश करें',
    back: 'वापस',
    next: 'आगे',
    done: 'हो गया',
    yes: 'हाँ',
    no: 'नहीं',
    ok: 'ठीक है',
    on: 'चालू',
    off: 'बंद',
    enable: 'चालू करें',
    disable: 'बंद करें',
    loading: 'लोड हो रहा है…',
    wait: 'एक पल…',
    saved: 'सेव हो गया',
    error: 'गड़बड़ी',
    errorCode: (status: number) => `गड़बड़ी ${status}`,
    gatewayUnavailable: 'हब तक नहीं पहुँच सकते — कृपया फिर से कोशिश करें।',
    notFromGateway: 'यह फ़ाइल हब से नहीं है',
    stationAnswersAgain: 'स्पीकर फिर से जवाब दे रहा है — कृपया फिर से कोशिश करें।',
    more: 'और',
    show: 'दिखाएँ',
    hide: 'छिपाएँ',
    open: 'खोलें',
    copy: 'कॉपी करें',
    copied: 'कॉपी हो गया',
    search: 'खोजें',
    nothingFound: 'कुछ नहीं मिला',
    language: 'भाषा',
    minutes: (n: number) => `${n} ${plural(n, { one: 'मिनट', other: 'मिनट' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'सेकंड', other: 'सेकंड' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'घंटा', other: 'घंटे' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'दिन', other: 'दिन' })}`,
};

export default hi;

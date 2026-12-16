// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const tl: PartialTranslation<typeof ru> = {
    save: 'I-save',
    cancel: 'Kanselahin',
    close: 'Isara',
    delete: 'Burahin',
    remove: 'Tanggalin',
    add: 'Magdagdag',
    edit: 'I-edit',
    retry: 'Subukan muli',
    back: 'Bumalik',
    next: 'Susunod',
    done: 'Tapos na',
    yes: 'Oo',
    no: 'Hindi',
    ok: 'OK',
    on: 'Naka-on',
    off: 'Naka-off',
    enable: 'I-on',
    disable: 'I-off',
    loading: 'Naglo-load…',
    wait: 'Isang sandali…',
    saved: 'Na-save na',
    error: 'Error',
    errorCode: (status: number) => `Error ${status}`,
    gatewayUnavailable: 'Hindi makontak ang Hub — subukan muli.',
    notFromGateway: 'Hindi galing sa Hub ang file',
    stationAnswersAgain: 'Sagot ulit ang Speaker — subukan muli.',
    more: 'Pa',
    show: 'Ipakita',
    hide: 'Itago',
    open: 'Buksan',
    copy: 'Kopyahin',
    copied: 'Nakopya na',
    search: 'Maghanap',
    nothingFound: 'Walang nahanap',
    language: 'Wika',
    minutes: (n: number) => `${n} ${plural(n, { one: 'minuto', other: 'minuto' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'segundo', other: 'segundo' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'oras', other: 'oras' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'araw', other: 'araw' })}`,
};

export default tl;

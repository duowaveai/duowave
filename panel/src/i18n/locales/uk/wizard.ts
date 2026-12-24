// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const uk: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `«${name}»`),
    title: (name: string) => `Установити ${name}`,
    lead: 'Я встановлю все потрібне і скажу, коли його можна буде покликати.',
    what: 'Що буде встановлено',
    rights: 'Дозволити одразу',
    cancel: 'Не зараз',
    start: 'Установити все',
    close: 'Закрити',
    hide: 'Згорнути',
    retry: 'Повторити',
    open: 'Відкрити',
    later: 'Продовжте з картки додатка — майстер покаже, де зупинилося.',
    resume: 'Продовжити встановлення',

    sizeMb: (mb: number) => `${mb} МБ`,

    stepCharacter: (name: string) => `${name} відповідатиме вдома`,
    stepVoice: 'Голос на комп’ютері',
    stepApp: (name: string) => `${name} запускається`,


    sayWord: (word: string) => `Скажіть: «${word}, як справи?»`,
    sayPhrase: (word: string, phrase: string) => `Скажіть: «${word}, ${phrase}»`,
    vpnPhrase: 'увімкни VPN',
    readyApp: (name: string) => `Готово: ${name} працює`,
    settling: (name: string) => `${name} ще налаштовується`,
    settlingModel: (name: string, percent: number) => `${name} налаштовується · модель ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} налаштовується · голос ${percent} %`,
    settlingStalled: (name: string) => `${name} налаштовується · завантаження зупинилося — повторюю`,
    settlingAway: (name: string) => `${name} налаштовується · чекає на комп’ютер`,
    settlingFailed: (name: string) => `${name}: голос не встановився`,
    settlingTitle: (name: string) => `${name} налаштовується`,
    settlingAbout: 'Персонаж і його слово вже на місці. Голос встановлюється на комп’ютері — поки відповідає попередній голос, новий включиться сам.',
    settlingModelRow: 'Модель голосу',
    settlingModelWait: 'готую завантаження',
    settlingModelDone: 'установлено',
    settlingAwayLong: 'комп’ютер не на зв’язку — продовжить, коли повернеться',
    settlingVoiceRow: 'Голос героя',
    settlingVoiceOn: 'включається',
    settlingVoiceLater: 'після моделі',
    settlingDrop: 'Не стежити',
    settlingNothingToRetry: 'Повторювати нема чого: голос уже не чекає на модель.',
    pillWaits: (name: string) => `${name} — чекає на колонку`,
    pillPreparing: (name: string) => `${name} — готую на колонці`,
    pillBlocked: (name: string) => `${name}: колонка не може завантажити свій набір`, 
    blockedTitle: (name: string) => `${name} поки не встановлюється`,
    blockedText: (why: string) => `Колонка не може завантажити набір із цим персонажем. Я пробую знову що дві хвилини. Причина: ${why}`, 
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'стрічка не відповідає',
    blockedDrop: 'Не встановлювати',
    blockedKeep: 'Чекати',
    pillGoing: (name: string, percent: number) => `Встановлюю ${name}, ${percent} %`,
    pillMany: (count: number, percent: number) => `Встановлюю ${count} ${plural(count, { one: 'додаток', few: 'додатки', many: 'додатків', other: 'додатка' })}, ${percent} %`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Готово: ${name}`,
    engineSection: 'Модель голосу',
    engineOnReady: (engine: string) => `Голос на ${engine} — її вже встановлено`,
    engineOther: 'Вибрати іншу',
    engineReady: 'вже на комп’ютері',
    engineLoading: (percent: number) => `завантажується · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `завантажиться ${gb} ГБ · оперативної пам’яті близько ${ram} ГБ`,
    engineWay: { snapshot: 'голос уже готовий для неї', reference: 'робить голос за зразком', none: '' },
    engineNoRoom: (need: string, free: string) => `не вміститься: потрібно ${need} ГБ, вільно ${free} ГБ`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `На комп’ютері вільно ${free} ГБ: ${names.join(' і ')} не ${names.length > 1 ? 'вмістяться' : 'вміститься'}. ${fit} ${size ? `вміститься — ${size} ГБ` : 'вже встановлено'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `На комп’ютері вільно ${free} ГБ. Найменшій моделі, ${smallest}, потрібно ${need} ГБ. Звільніть ще ${more} ГБ.`,
    ramShort: (need: string, free: string) => `Оперативної пам’яті впритул: голосу потрібно близько ${need} ГБ, вільно ${free} ГБ — може гальмувати.`,
    turboAway: (computer: string) => `Комп’ютер «${computer}» не на зв’язку — голос установиться, коли він прокинеться. Вибір збережеться.`,
    stepModel: (engine: string, computer: string) => `Модель ${engine} на «${computer}»`,
    stepVoiceOn: (name: string, computer: string) => `Голос «${name}» на «${computer}»`,
    doneTitle: 'Готово',
    alice: 'Колонка', 
};

export default uk;

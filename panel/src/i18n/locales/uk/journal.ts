// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const uk: PartialTranslation<typeof ru> = {
    keepNone: 'Не зберігати',
    keepWeek: 'Тиждень',
    keepMonth: 'Місяць',
    keepYear: 'Рік',
    keepDays: (days: number) => `${days} дн.`,
    noSessions: 'Хаб не повернув сесії. Спробуйте пізніше.',

    stationTitle: 'Колонка',
    disconnected: (ago: string) => `від’єднався ${ago}`,
    connected: (ago: string) => `під’єднаний ${ago}`,
    firmware: 'прошивка',
    events: 'подій',
    canSpeak: 'уміє говорити',
    yandexOn: 'Хмара колонки на зв’язку',
    yandexOff: 'Немає хмари колонки',

    noWords: 'Без слів',
    quote: (text: string) => `«${text}»`,
    quotePartial: (text: string) => `«${text}…»`,
    playAt: (time: string) => ` о ${time}`,
    noSteps: 'Кроків немає: запит закінчився, не почавшись.',

    keepLabel: 'Зберігати журнал',
    keepAria: 'Скільки зберігати журнал запитів',
    deleteAllNow: 'Весь журнал запитів видалиться зараз.',
    deleteOlderNow: (days: number) => `Запити старші за ${days} дн. видаляться зараз.`,
    delete: 'Видалити',

    requests: 'Запити',
    notKept: 'не зберігаються',
    keptFor: (days: number) => `зберігаються ${days} дн.`,
    emptyStation: 'Поки порожньо. Спитайте колонку, і запит з’явиться тут, поки вона відповідає.',
    emptyComputer: 'Поки порожньо. Натисніть «Сказати» і спитайте, і запит з’явиться тут, поки DuoWave відповідає.',
    loading: 'Завантажую…',
    more: 'Ще',

    noRightStation: 'Що говорили колонці, бачить той, кому адміністратор дав право на журнал.',
    noRightComputer: 'Що говорили DuoWave, бачить той, кому адміністратор дав право на журнал.',
    unsupported: 'Поки не вміємо',
    unsupportedEmpty: 'Порожньо: усе, про що просили, хтось обслугував.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `словом «${name ?? '…'}»` : activator === 'button' ? 'кнопкою' : activator === 'answer' ? 'відповідь на питання' : 'текстом',
    firstWord: (time: string) => `перше слово за ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `токени ${input} → ${output}${cached ? `, із кешу ${cached}` : ''}${rounds > 1 ? `, кіл ${rounds}` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Мислення',
    thinkingCard: (tokens: string, n: number) => `картка ${tokens} ${n >= 1000 ? 'токенів' : plural(n, { one: 'токен', few: 'токени', many: 'токенів', other: 'токенів' })}`,
    thinkingFast: (step: string) => `швидкий шлях: ${step}`,
    thinkingOpened: (groups: string) => `відкрито: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'коло', few: 'кола', many: 'кіл', other: 'кіл' })}`,
    thinkingFirstWord: (time: string) => `перше слово ${time}`,
    thinkingShadow: {
        hit: 'картка в тіні: вистачило б',
        miss: 'картка в тіні: не вистачило б',
        none: 'картка в тіні: інструменти не знадобилися',
    },
    thinkingWaits: (n: number) => `чекали: ${n}`,
    thinkingNext: {
        cut: 'перебили',
        repeated: 'повторили',
        not_that: 'не те',
        answered: 'відповіли на питання',
    },
    thinkingGroups: {
        weather: 'погода',
        news: 'новини',
        calendar: 'календар',
        timers: 'таймери',
        alarms: 'будильники',
        memory: 'пам’ять',
        works: 'роботи',
        music: 'музика',
        radio: 'радіо',
        sound: 'звук',
    },
};

export default uk;

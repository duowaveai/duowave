// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const words: PartialTranslation<typeof ru> = {
    modeRelay: 'Аліса',
    modeGateway: 'Аліса + ваш ШІ',
    modeOwn: 'Ваш ШІ',
    modeUnavailable: 'Цей режим тут зараз не ввімкнути.',
    modeGroup: 'Хто відповідає',
    switching: 'Перемикаю — колонка перепідключиться за кілька секунд…',
    reconnecting: 'Колонка перепідключається в новий режим…',
    collapse: 'згорнути',
    more: 'докладніше',
    adminSwitches: ' Перемикає адміністратор.',
    yandexEar: 'Слух Яндекса',
    yandexEarNote: 'Без власного слуху питання розпізнає Яндекс, а відповідає ваш ШІ. Голос при цьому йде в хмару Яндекса.',
    autoNow: (mode, reason, since, from) => `Зараз «${mode}»: ${reason} з ${since}. Вернуся до «${from}», коли він з'явиться.`,
    stayIn: (mode) => `Залишитися в «${mode}»`,
    warnTitle: 'Обрано голос Аліси — без Яндекса він не звучить',
    warnText: 'У режимі «Ваш ШІ» натомість говоритиме наш голос (або колонка замовкне, якщо немає власного голосового сервера). Оберіть свій голос — або продовжте так.',
    pickOwnVoice: 'Обрати свій голос',
    proceed: 'Продовжити',
    cancel: 'Скасувати',
    whoAnswered: 'Хто скільки відповів',
    relayObserves: 'Режим «Аліса»: відповідає Аліса, DuoWave лише спостерігає.',
    warmingUp: "DuoWave розігрівається — це з'явиться за секунду.",
    legendOwn: 'свій',
    legendYandex: 'Яндекс',
    legendOff: 'вимк',
    capabilities: (n) => `${n} ${plural(n, { one: 'можливість', few: 'можливості', many: 'можливостей', other: 'можливості' })}`,
    sayToStation: "Скажіть щось колонці — тут з'явиться, хто відповідав.",
    servedSince: (own, yandex) => `обслужено з запуску: нами — ${own} · Яндексом — ${yandex}`,
    couldNot: (n) => ` · не змогли — ${n}`,
    recentRequests: 'Останні запити',
    conversationHistory: 'Історія розмов',
    notYet: 'Поки не вміємо',
    allCount: (n) => `Усі ${n}`,
    quoted: (text) => `«${text}»`,
};

export default words;

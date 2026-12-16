// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const uk: PartialTranslation<typeof ru> = {
    reading: 'Читаю…',
    // «How it learns»
    learnTitle: 'Як воно вчиться',
    learn: 'Учитися вночі',
    learnAbout:
        'Вночі сон шукає в журналі подій, де ви поправили «Чуття» або вікно розмови, і знаходить приклади та зсуви порогів — за простими правилами, без моделі. Ніч можна запустити зараз у «Пам’ять → Сон».',
    learnOff: 'Вимкнено: «Чуття» вирішує, як задано в коді.',
    apply: 'Застосовувати самій',
    applyAbout: 'Знайдене за ніч одразу йде в справу, прибрати його можна тут. Вимкнено — кожне чекає на «Прийняти».',
    onlySee: 'Міняти це може лише той, хто має право міняти налаштування.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Чекає рішення · ${n}`,
    waitingAbout: 'Доки його не прийнято, «Чуття» ним не користується.',
    accept: 'Прийняти',
    reject: 'Відхилити',
    acceptAll: 'Прийняти все',
    rejectAll: 'Відхилити все',
    // «In use»
    inUseTitle: 'У справі',
    noneInUse: 'Поки нічого: «Чуття» вирішує, як задано в коді.',
    remove: 'Прибрати',
    reset: 'Повернути як було',
    resetTitle: 'Повернути як було?',
    resetText:
        'Усі приклади та зсуви порогів, що зараз у справі, підуть, і «Чуття» знову вирішує, як задано в коді. Те, що чекає рішення, залишиться.',
    resetOk: 'Повернути',
    // An example
    forSense: '«Чуття»',
    forWindow: 'Вікно розмови',
    rights: {
        self: 'відповідати самій',
        new: 'нове завдання агенту',
        work: 'до роботи, про яку йдеться',
        take: 'сказано дому: брати',
    },
    whys: {
        undone: 'завдання одразу зупинили',
        moved: 'слова переміщено в іншу роботу',
        gave_away: 'обличчя саме віддало завдання',
        asked_agent: 'звернулися по агента',
        again: 'повторили зі словом пробудження',
    },
    // Thresholds
    thresholdsTitle: 'Пороги',
    thresholdsAbout:
        'Ніч зсуває поріг щонайбільше на 0,05 і лише після 20 рішень від останнього зсуву: помилки вище порогу піднімають його, поправлені відповіді «сама» трохи нижче — опускають.',
    keys: {
        agent: 'Віддати агенту',
        small: (lang: string) => `Мала модель · ${lang}`,
        seat: (lang: string) => `Місце «Чуття» · ${lang}`,
    },
    keyAbout: {
        agent: 'Наскільки «Чуття» впевнене, щоб саме віддати завдання агенту.',
        small: 'Наскільки мала модель має бути впевнена, щоб її відповідь устоялася.',
        seat: 'Наскільки модель місця «Чуття» має бути впевнена, щоб її відповідь устоялася.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · у коді ${code}` : `${now}, як у коді`),
    bounds: (min: string, max: string) => `від ${min} до ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `помилок вище порогу: ${wrong}, поправлених нижче: ${missed}, рішень: ${decisions}`,
    removeMove: (then: string) => `Прибрати — повернеться ${then}`,
    // «Last 7 days»
    weekTitle: 'За 7 днів',
    weekAbout: 'З журналу подій.',
    picks: 'Куди йшли слова',
    by: {
        sense: '«Чуття»',
        face: 'Обличчя',
        reader: 'Читання фрази',
        rules: 'Правила',
    },
    decisions: 'Рішень «Чуття»',
    corrections: 'Поправок',
    moved: 'Слова переміщено',
    receipts: 'Сказала «зроблено» без підтвердження',
    offers: 'Запропонувала віддати агенту',
    offersLine: (yes: number, no: number, late: number) => `так ${yes} · ні ${no} · пізно ${late}`,
    window: 'Вікно розмови',
    windowLine: (taken: number, dropped: number, missed: number) => `узяло ${taken} · не взяло ${dropped} · марно ${missed}`,
};

export default uk;

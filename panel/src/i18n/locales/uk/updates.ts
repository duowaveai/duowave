// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

import { plural } from '../../format';

const WILL: Record<number, string> = { 2: 'Оновляться два пристрої', 3: 'Оновляться три пристрої', 4: 'Оновляться чотири пристрої' };

export default {
    lead: 'Яка версія встановлена на кожному пристрої.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Вийшла версія ${version}`,
    urgent: (version: string) => `Термінове оновлення ${version}`,
    will: (names: string, several: boolean) => (several ? `Оновляться: ${names}` : `Оновиться: ${names}`),
    willCount: (n: number) => WILL[n] ?? `${plural(n, { one: 'Оновиться', other: 'Оновляться' })} ${n} ${plural(n, { one: 'пристрій', few: 'пристрої', many: 'пристроїв', other: 'пристрою' })}`,
    now: (version: string) => `Зараз встановлено ${version}`,
    whatsNew: 'Що нового',
    whatsNewIn: (version: string) => `Що нового в ${version}`,
    whatsNewHere: 'Що нового в цій версії',
    all: 'Оновити все',
    one: 'Оновити',
    onlyOwner: 'Оновити може лише власник.',
    urgentAuto: 'Виправляє важливе. DuoWave сам установить його протягом години, можна й зараз.',
    urgentManual: 'Виправляє важливе. Установіть його якнайшвидше.',

    // An update goes
    goes: (version: string) => `Встановлюємо ${version}`,
    doneOf: (done: number, total: number) => `${done} з ${total}`,
    left: { mac: 'Залишився Mac', computer: 'Залишився комп’ютер', speaker: 'Залишилася колонка' },
    inTurn: 'Пристрої оновлюються по черзі',

    // Everything is fresh
    fresh: 'Усе оновлено',
    version: (version: string) => `Версія ${version}`,
    newest: (checked: string) => `Новішої немає. ${checked}`,
    checkedToday: (time: string) => `Перевірено сьогодні о ${time}`,
    checkedYesterday: (time: string) => `Перевірено вчора о ${time}`,
    checkedOn: (day: string, time: string) => `Перевірено ${day} о ${time}`,
    checking: 'Перевіряю, чи немає нової версії',
    check: 'Перевірити',
    notRead: 'Не вдалося дізнатися про нові версії',
    notReadYet: 'Нові версії ще не перевірялися',
    noFeed: 'Нові версії тут не перевіряються',
    noFeedSub: 'Не вказано, звідки їх брати.',

    // The computer sleeps
    asleep: (name: string) => `${name} спить`,
    speakerWaits: 'Колонка чекає на нього, щоб оновитися.',
    later: 'Коли він прокинеться, оновлення почнеться само.',
    itself: 'Він оновиться, коли прокинеться.',
    wake: { mac: 'Розбудити Mac', computer: 'Розбудити комп’ютер' },
    waking: 'Буджу…',
    notWoke: { mac: 'Mac не прокинувся. Оновлення почнеться само, коли він буде на зв’язку.', computer: 'Комп’ютер не прокинувся. Оновлення почнеться само, коли він буде на зв’язку.' },
    whenAwake: 'Оновити, коли прокинеться',
    callOff: 'Скасувати',

    // It did not go in
    failed: 'Нова версія не встановилася',
    retry: 'Спробувати ще раз',

    // Only by hand
    byHand: 'Звідси її не встановити. Що зробити, написано біля пристрою.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Пристрої по порядку',
    devices: 'Пристрої',
    fromTo: (from: string, to: string) => `З ${from} на ${to}`,
    only: { itself: 'Завантажить нову версію', mac: 'Візьме нову версію з Mac', computer: 'Візьме нову версію з комп’ютера' },
    first: { itself: 'Першим, завантажить нову версію', speaker: 'Першою, завантажить нову версію', mac: 'Першою, візьме нову версію з Mac', computer: 'Першою, візьме нову версію з комп’ютера' },
    next: { itself: 'Слідом, завантажить нову версію', mac: 'Слідом, візьме нову версію з Mac', computer: 'Слідом, візьме нову версію з комп’ютера' },
    short: { first: 'Першим', firstSpeaker: 'Першою', next: 'Слідом' },
    waits: 'Чекає своєї черги',
    waitsFor: { mac: 'Чекає на Mac', computer: 'Чекає на комп’ютер' },
    downloads: 'Завантажує нову версію',
    sends: { mac: 'Mac передає їй нову версію', computer: 'Комп’ютер передає їй нову версію' },
    installs: 'Встановлює нову версію',
    restarts: 'Перезапускається',
    tries: 'Пробує нову версію',
    done: 'Готово',
    sleeps: 'Спить',
    sleepsLater: 'Спить, оновиться, коли прокинеться',
    unknown: 'Не на зв’язку',

    // Under the list
    willRestart: 'Під час оновлення DuoWave перезапуститься.',
    willRestartEach: 'Під час оновлення DuoWave на кожному пристрої перезапуститься.',
    keepOn: { mac: 'Поки триває оновлення, не вимикайте Mac.', computer: 'Поки триває оновлення, не вимикайте комп’ютер.' },
    goesBack: (version: string) => `Якщо нова версія на колонці не запуститься, колонка сама повернеться до ${version}.`,
    whyFirst: { mac: 'Нову версію колонці передає Mac, тому він перший.', computer: 'Нову версію колонці передає комп’ютер, тому він перший.' },
    phoneApp: (store: string) => `Додаток на телефоні оновлюється через ${store}.`,
    trialTrying: (version: string, until: string) => `Колонка пробує версію ${version} до ${until}. Якщо версія не запуститься, колонка сама повернеться до попередньої.`,
    trialWaiting: 'Нова версія пройшла пробу. DuoWave перезапуститься на кілька секунд, коли колонка замовкне.',
    trialStuck: (version: string, why: string) => `Версія ${version} працює, але не записалася на колонку. ${why}`,
    trialAppsPaused: 'Додатки колонки на час проби вимкнені, потім вони ввімкнуться самі.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'перевірити зараз', auto: 'оновлювати колонку автоматично', alone: { mac: 'оновити її без Mac', computer: 'оновити її без комп’ютера' }, notes: 'що нового в цій версії' },
    checkNow: 'Перевірити зараз',
    auto: 'Оновлювати колонку автоматично',
    autoSub: { mac: 'Коли оновиться Mac, він сам передасть нову версію колонці', computer: 'Коли оновиться комп’ютер, він сам передасть нову версію колонці' },
    alone: { mac: 'Оновити колонку без Mac', computer: 'Оновити колонку без комп’ютера' },
    aloneSub: 'Вона сама завантажить нову версію',
    aloneTitle: { mac: 'Оновити колонку без Mac?', computer: 'Оновити колонку без комп’ютера?' },
    aloneText: {
        mac: 'Зазвичай нову версію колонці передає Mac. Без нього вона сама завантажить її, перевірить підпис і спробує. Якщо нова версія не запуститься, колонка повернеться до попередньої. Коли Mac буде на зв’язку, оновіть DuoWave і на ньому.',
        computer: 'Зазвичай нову версію колонці передає комп’ютер. Без нього вона сама завантажить її, перевірить підпис і спробує. Якщо нова версія не запуститься, колонка повернеться до попередньої. Коли комп’ютер буде на зв’язку, оновіть DuoWave і на ньому.',
    },

    // The strip over a place
    strip: 'Нова версія DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Докладніше',
    hide: 'Приховати до наступної версії',
};

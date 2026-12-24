// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const uk: PartialTranslation<typeof ru> = {
    attention: 'Варто глянути',
    hearing: 'Слух',
    whereHere: 'тут',
    whereHelper: 'помічник',
    whereCloud: 'хмара',
    whereYandex: 'Yandex',
    whereAlice: 'Аліса',
    voice: 'Голос',
    and: 'і',
    // The state on the right
    works: 'працює',
    broken: 'не працює',
    notChosen: 'не вибрана',
    limit: 'ліміт',
    look: 'є зауваження',
    preparing: (percent: number | null) => (percent === null ? 'готується' : `готується, ${percent}%`),
    off: 'вимкнено',
    starting: 'запускається',
    downloading: (percent: number | null) => (percent === null ? 'завантажується' : `завантажується, ${percent}%`),
    stopping: 'зупиняється',
    failed: 'збій',
    paused: 'чекає на «Повторити»',
    notHere: 'не на цьому комп\'ютері',
    // Hearing
    hearHere: 'Розпізнає мовлення на цьому комп\'ютері',
    hearHereStation: 'Мовлення розпізнає сама колонка',
    hearBy: (name: string) => `Мовлення розпізнає «${name}»`,
    hearCloud: (name: string) => (name ? `Мовлення розпізнається в хмарі, ${name}` : 'Мовлення розпізнається в хмарі'),
    hearYandex: 'Мовлення розпізнає хмара колонки',
    hearNone: 'Зараз ніхто не розпізнає мовлення',
    // Model
    whereHearing: 'Де розпізнається мовлення',
    whereVoice: 'Де звучить голос',
    whereModel: 'Де думає модель',
    whereAbout: 'Вибраний пристрій працює, доки він на зв\'язку. Коли його немає, дім бере наступний за порядком.',
    whereHome: 'Як вирішить дім',
    whereHomeSub: 'За порядком Turbo в «Пристроях»',
    whereNow: 'Працює зараз',
    whereAway: 'Не на зв\'язку',
    modelAuto: (provider: string) => `${provider}, швидку й розумну модель DuoWave вибирає сам`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, швидка ${fast}, розумна ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Швидка в ${fastProvider}, розумна в ${smartProvider}`,
    modelEnv: (title: string, model: string) => `З налаштувань запуску: ${title}, ${model}`,
    modelNone: 'Модель ще не вибрана',
    // Voice
    speakHere: 'Відповідає вголос на цьому комп\'ютері',
    speakHereStation: 'Вголос відповідає сама колонка',
    speakBy: (name: string) => `Вголос відповідає «${name}»`,
    speakCloud: (name: string) => (name ? `Голос іде з хмари, ${name}` : 'Голос іде з хмари'),
    speakAlice: 'Відповідає голосом колонки',
    speakNone: 'Зараз ніхто не відповідає вголос',
    // Agent
    agentBox: 'У власній машині з Linux на цьому комп’ютері',
    agentElsewhere: 'Для цього комп’ютера вбудованого агента поки немає. Свого агента можна підключити на сторінці «Агент».',
    // Connections
    connectedNone: 'Поки нічого не підключено',
    connectedMore: (names: string, more: number) => `${names} і ще ${more}`,
    connectedCount: (n: number) => `підключено ${n}`,
    connectedZero: 'немає',
    // Devices
    count: (n: number) => (['один', 'два', 'три', 'чотири'][n - 1] ?? String(n)),
    hears: 'чує',
    thinks: 'думає',
    speaks: 'говорить',
    thisComputer: 'Цей комп\'ютер',
    offline: (n: number) => `не на зв'язку: ${n}`,
    // This computer
    launchAtLogin: 'Запускати під час входу',
    launchAtLoginSub: 'DuoWave стартує разом із комп\'ютером і працює у фоні.',
    keepAwake: 'Не давати комп\'ютеру засинати',
    keepAwakeSub: 'Агент завершує роботи, поки вас немає. Екран може гаснути.',
};

export default uk;

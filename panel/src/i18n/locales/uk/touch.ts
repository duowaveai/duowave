// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'крок', few: 'кроки', many: 'кроків', other: 'кроку' });

const uk: PartialTranslation<typeof ru> = {
    reading: 'Читаю…',
    notHere: 'Керування екраном працює в додатку DuoWave на Mac із Apple silicon.',

    // Model
    modelSection: 'Модель',
    modelTitle: 'Dexter-1',
    phaseOff: 'Вимкнено',
    phaseMissing: 'Не завантажена',
    phaseInstalling: 'Завантажую',
    phaseReady: 'Завантажена, спить до команди',
    onDisk: (size: string) => `${size} на диску`,
    phaseStarting: 'Запускаю',
    phaseRunning: 'Працює',
    sleepTitle: 'Модель засинає',
    sleepSub: 'Спляча модель віддає близько 4,2 ГБ пам’яті, а перша команда після сну чекає на її запуск, до хвилини.',
    sleepNeverSub: 'Модель не засинає і тримає близько 4,2 ГБ пам’яті, зате команди починаються одразу.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Через ${minutes} хв без команд` : `Через ${minutes / 60} год без команд`),
    sleepNever: 'Ніколи',
    phaseFailed: 'Не запустилася',
    download: (size: string) => `Завантажити, ${size}`,
    phaseOutdated: 'Вийшла нова версія',
    update: (size: string) => `Оновити, ${size}`,
    updateNote: (size: string) => `Вийшла нова версія Dexter. Модель уже на диску: завантажаться лише її програми, ${size}.`,
    cancel: 'Скасувати',
    retry: 'Повторити',
    stepChecking: 'Перевіряю комп’ютер',
    stepServer: "Збираю середовище сервера Dexter",
    stepClient: "Збираю середовище клієнта Dexter",
    stepModel: (got: string, total: string) => `Завантажую модель: ${got} із ${total}`,
    stepVerifying: 'Звіряю файли',
    downloadNote: (size: string) =>
        `Завантажується лише Dexter-1 і середовище для нього, ${size}. Слух, голос і мислення — ті, що вже вибрані в DuoWave. Поки модель працює, вона займає близько 4,2 ГБ пам’яті, а без команд засинає: коли — вибирається нижче.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} ГБ пам’яті`,
    machineChip: 'Mac',
    checkAgain: 'Перевірити ще раз',
    notThisMac: 'Нема на цьому комп’ютері: для керування екраном потрібен Mac із Apple silicon.',
    lowMemory: 'Мало пам’яті: потрібно від 8 ГБ.',
    tightOn: 'Усе одно увімкнути',
    tightText: (memory: number) => `Пам’яті впритул, ${memory} ГБ: керування екраном запуститься, але іншим програмам стане тісно.`,
    paused: 'Сервер Dexter впав тричі за п’ять хвилин і чекає.',
    remove: 'Вилучити модель',
    removeAsk: 'Вилучити модель Dexter-1?',
    removeText: 'Вилучаться модель і її середовище. Повернути — лише завантаживши знову.',

    // Permissions
    permissionsSection: 'Дозволи macOS',
    accessibility: 'Універсальний доступ',
    accessibilitySub: 'Натискати й друкувати в інших програмах.',
    screen: 'Запис екрана',
    screenSub: 'Бачити екран, щоб зрозуміти, куди натиснути.',
    allowed: 'Дозволено',
    allow: 'Дозволити',
    permissionHint: 'Якщо система не спитала, увімкніть DuoWave у «Системних налаштуваннях», що відкрилися. Запис екрана може запрацювати лише після перезапуску DuoWave.',

    // Shared with DuoWave
    sharedSection: 'Бере з DuoWave',
    thinkingTitle: 'Мислення для екрана',
    thinkingNone: 'Модель не вибрана: виберіть її в «Моделі».',
    online: 'через інтернет',
    noPictures: 'Ця модель не бачить картинки. Для керування екраном потрібна модель, яка їх бачить.',
    hearingVoice: 'Слух і голос відповіді',
    hearingVoiceSub: 'Ті самі, що в «Голос і слух».',
    open: 'Відкрити',

    // How to call it
    callSection: 'Як кликати',
    keyTitle: 'Своя клавіша',
    keySub: 'Тримайте її й говоріть: фраза одразу стає командою для екрана.',
    keyChange: 'Змінити',
    keyTaken: 'Цю клавішу тримає інша програма: виберіть іншу.',
    keyUnreadable: 'Це не схоже на клавішу: виберіть іншу.',
    voiceTitle: 'Голосом',
    voiceSub: 'Почніть зі слів «На комп’ютері»: «На комп’ютері, відкрий Нотатки». Або натисніть «Керувати голосом»: кожна фраза стане командою, поки не скажете «досить».',
    listen: 'Керувати голосом',
    listeningTitle: 'Слухаю команди',
    listeningSub: 'Кожна фраза — команда для екрана. Скажіть «досить» або натисніть кнопку, щоб закінчити.',
    listenStop: 'Досить',
    listenOnTitle: 'Слухати далі після команди',
    listenOnSub: 'Після команди голосом мікрофон лишається увімкненим. Поки екран працює, його можна виправити, запитати «що робиш?» або сказати «потім …». Скажіть «досить», щоб закінчити.',
    aloudTitle: 'Відповідати голосом',
    aloudSub: 'Відповіді екрана звучать уголос. Якщо вимкнути, їх видно на острівці, а про кінець роботи скаже сповіщення.',
    commandTitle: 'Або напишіть',
    commandPlaceholder: 'Наприклад: відкрий Нотатки і створи нотатку «Купити хліб»',
    commandGo: 'Зробити',
    commandTry: 'Спробувати без натискань',
    commandTryHint: 'Один крок на справжньому екрані: те, що модель натиснула б, позначиться на екрані, нічого не натиснеться',

    // Safety
    safetySection: 'Безпека',
    mayTitle: 'Що можна на екрані',
    maySub: 'Надіслати, купити чи видалити — лише з вашого «так».',
    whoTitle: 'Хто може кликати голосом',
    whoValue: 'Лише ви',
    whoStations: 'Ви й колонки дому',
    whoSub: 'З цього Mac: своєю клавішею, кнопкою й словами «На комп’ютері…». З колонок — ні.',
    whoStationsSub: 'З цього Mac і з колонок дому: «Алісо, на комп’ютері…».',
    whoStationsWarn: 'Голоси поки не розрізняються: команду екрану зможе дати будь-хто поруч із колонкою.',
    phonesTitle: 'Телефони',
    phonesSub: 'Голосові команди екрану з телефонів дому, удома й поза домом. Надіслати, купити чи видалити — лише на цьому Mac.',

    // A work acts
    actingTitle: 'DuoWave керує екраном',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · зроблено ${done} ${steps(done)}` : line),
    actingStarted: 'Починаю',
    stop: 'Зупинити',
    escapeHint: 'Escape або ваша миша теж зупиняють.',

    // The rights sheet
    rightAct: 'Натискати й друкувати',
    rightActSub: 'У додатках, для яких нижче немає свого правила.',
    rightOpen: 'Відкривати додатки',
    rightDangerous: 'Надсилати, купувати, видаляти',
    rightDangerousSub: 'Лише з вашим «так» у вікні DuoWave: ані голосом, ані в пігулці.',
    rightOnline: 'Показувати екран моделі через інтернет',
    rightOnlineSub: 'Коли мислення думає не на цьому Mac, знімки екрана йдуть туди.',
    passwords: 'Паролі й дані карток',
    passwordsSub: 'Їх вводите лише ви.',
    never: 'Ніколи',
    appsTitle: 'Додатки',
    appsNone: 'Правило з’явиться тут після відповіді «Завжди» на питання «Натискати й друкувати в…?». Питання приходить, коли «Натискати й друкувати» — «Питати».',
    appRemove: 'Прибрати',
    neverApps: 'DuoWave, «В’язка ключів» і «Паролі» — ніколи, що б не стояло в листі.',
    limitsTitle: 'Межі',
    steps: 'Кроків на одну команду',
    minutes: 'Хвилин на одну команду',

    // The key
    keyWindow: 'Клавіша керування екраном',
    keyRecord: 'Записати',
    keyPress: 'Натисніть комбінацію',
    keyCancel: 'Скасувати',
    keyNeedsModifier: 'Потрібна комбінація з ⌃, ⌥ чи ⌘.',
    keyUnknown: 'Цю клавішу не можна взяти.',
    keyDefault: (label: string) => `Як було: ${label}`,
    keyHint: 'Тримайте, поки говорите. Відпустили — DuoWave починає.',

    // The switch
    onTitle: 'Керування екраном на цьому Mac',
    onSub: 'DuoWave натискає й друкує на екрані за вашою командою. Модель Dexter-1 працює на цьому Mac.',
    experimental: 'Експериментальна функція',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Кроки команди',
    notesTitle: 'Нотатки до додатків',
    notesSub: 'Підказки, які DuoWave читає, поки працює в додатку.',
    notesHint: 'Кожен рядок — окрема нотатка, не більше п’яти на додаток. Нотатки не скасовують питання з «Що можна на екрані».',
    notesNoApps: 'Додатки з’являться тут, коли DuoWave попрацює в них і ви відповісте «Завжди».',
    notesPlaceholder: 'Наприклад: відповідай лише в особистих чатах',
    notesSave: 'Зберегти',
    notesCancel: 'Скасувати',
    notesDelete: 'Вилучити нотатки',
    notesWith: 'З нотатками',
    notesAdd: 'Додати додаток',
    notesPick: 'Виберіть додаток',
    // The layer over the screen: the question in place
};

export default uk;

// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'розмова', few: 'розмови', many: 'розмов', other: 'розмови' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Сон вручну · ${day}, ${time}`,
    nightAt: (day: string) => `Ніч на ${day}`,
    running: 'Йде…',
    rolledBack: 'Відкачено. Усе, що вона зробила, повернулося.',
    didNothing: 'Нічого не робила.',
    stateDone: 'зроблено',
    stateNothing: 'без роботи',
    stateWaiting: 'чекає',
    stateFailed: 'збій',
    orderMerge: (said: string) => `Склеєно повтор: ${said}`,
    orderClose: (said: string) => `Більше не так: ${said}`,
    orderPast: (said: string) => `Пішло в історію: ${said}`,
    orderDate: (said: string) => `Дата замість «завтра»: ${said}`,
    orderAlias: (summary: string) => `Інше ім’я: ${summary}`,
    orderImportance: (said: string) => `Важливість перераховано: ${said}`,
    orderRewrite: (said: string) => `Переписано: ${said}`,
    quote: (text: string) => `«${text}»`,
    diary: (name: string, day: string) => `Щоденник: ${name} · ${day}`,
    homeSummary: (day: string) => `Підсумок дня для дому · ${day}`,

    offTitle: 'Рефлексія вимкнена',
    offAbout:
        'Увімкніть її, і вночі пам’ять обдумає розмови дня: склеїть повтори, закриє застаріле і напише підсумок дня. Вранці тут буде звіт, і будь-яку зміну можна скасувати.',
    turnOn: 'Увімкнути',
    nights: 'Ночі',
    sleeping: 'Сон іде…',
    runNow: 'Запустити сон зараз',
    sleepAt: (time: string, owner: string) => `Сон починається о ${time} за годинником ${owner}, якщо в увімкненої частини є робота.`,
    sleepingNow: 'Сон іде зараз.',
    pendingList: (n: number) => `Чекають рефлексії: ${conversations(n)}.`,
    pickModel: 'Вибрати модель пам’яті',
    reading: 'Читаю…',
    noNights: 'Ночей ще не було. Ніч без розмов минає без роботи.',
    unfinished: 'не завершена',

    nightTitle: 'Ніч',
    rollbackTitle: 'Відкотити ніч?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Усе, що зроблено цієї ночі, повернеться як було, а прочитане за ніч наступна ніч прочитає знову.'
            : parts.length === 1
              ? `Усе, що цієї ночі зробила частина сну «${parts[0]}», повернеться як було, а прочитане нею наступна ніч прочитає знову.`
              : `Усе, що цієї ночі зробили частини сну ${formatList(parts.map((part) => `«${part}»`))}, повернеться як було, а прочитане ними наступна ніч прочитає знову.`,
    rollbackOk: 'Відкотити',
    undone: 'скасовано',
    undo: 'Скасувати',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `з ${from}`,
    headManual: (day: string) => `Сон вручну, ${day}`,
    headNight: (day: string) => `Ніч на ${day}`,
    runningSpan: (span: string) => `Йде ${span}`,
    attempts: (n: number) => `спроб: ${n}`,
    thought: (n: number) => `обдумано: ${conversations(n)}`,
    rollBackNight: 'Відкотити ніч',
    rolledBackAt: (time: string) =>
        `Ніч відкачено о ${time}. Усе, що вона зробила, повернулося, а прочитане за ніч наступна ніч прочитає знову.`,
    parts: 'Частини сну',
    partsRunning: 'Частини сну ще працюють…',
    partsSilent: 'Частини сну нічого не сказали.',
    orderGroup: (n: number) => `Порядок · ${n}`,
    lessonsGroup: (n: number) => `Уроки робіт · ${n}`,
    lessonsAbout: 'Урок використовується в роботах папки, лише коли його прийнято. Відхилений більше не пропонується.',
    lessonAccept: 'Прийняти',
    lessonReject: 'Відхилити',
    lessonWaits: 'чекає рішення',
    lessonAccepted: 'прийнято',
    lessonRejected: 'відхилено',
    lessonClosed: 'більше не так',
    lessonNoFolder: 'папки більше немає',
    notesGroup: (n: number) => `Підсумки дня · ${n}`,
    summaryOrDiary: 'Підсумок або щоденник',
    nextStep: 'Висновки, уроки персонажів і плани на завтра з’являться наступним кроком рефлексії.',

    cloudTitle: 'Думати в хмарі?',
    cloudText: (title: string) => `Розмови, які обдумує пам’ять, підуть у ${title}. Модель удома обходиться без цього.`,
    cloudOk: 'Дозволити',
    brainName: 'модель відповідей',
    nowThinking: (title: string, model: string, where: string) => `Зараз думає ${title}, ${model}, ${where}`,
    whereCloud: 'в хмарі. Обдумане йде туди.',
    whereHome: 'удома. Назовні нічого не йде.',
    noHomeModel: 'Удома моделі немає, тож пам’ять чекає. Виберіть хмарну в списку або додайте домашню.',
    noBrainModel: 'На сторінці «Модель» модель не вибрано, тож пам’ять чекає.',
    modelGone: 'Цієї моделі більше немає на сторінці «Модель», тож пам’ять чекає. Виберіть іншу.',
    modelTitle: 'Модель пам’яті',
    modelAbout:
        'Думає за пам’ять: вночі рефлексія, потім розбір розмов. Її вибирають окремо від моделі відповідей, удома або в хмарі.',
    addHomeModel: 'Домашню модель додають на сторінці «Модель»: Ollama або LM Studio на цьому комп’ютері.',
    optionHome: 'Своя, вдома',
    optionHomeIs: (title: string, model: string) => `Своя, вдома: ${title}, ${model}`,
    optionBrain: 'Як у моделі відповідей',
    optionBrainIs: (title: string, model: string) => `Як у моделі відповідей: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Вдома',
    groupCloud: 'В хмарі',
    notInBrain: (model: string) => `${model}: її немає на сторінці «Модель»`,

    settingsTitle: 'Сон і рефлексія',
    waitingHere: 'Чекає модель пам’яті. Її вибирають вище, в розділі «Як запам’ятовує».',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Думає модель пам’яті ${title}, ${model}, ${cloud ? 'в хмарі' : 'вдома'}.`,
    sleepLabel: 'Сон',
    sleepAbout: (owner: string, zone: string | null) =>
        `Вночі, у тиху годину за годинником ${owner}${zone ? ` (${zone})` : ''}, якщо в увімкненої частини є робота.`,
    sleepTimeLabel: 'Час сну',
    runNowTitle: 'Сон зараз',
    runNowAbout: 'Запустити сон, не чекаючи ночі.',
    runShort: 'Запустити',
    reflection: 'Рефлексія',
    reflectionDefault: 'Типово вимкнена.',
    reflectionAbout:
        'Вночі обдумує розмови дня. Вранці звіт у розділі «За ніч», будь-яку зміну можна скасувати, а всю ніч відкотити.',
    partOrder: 'Порядок',
    partOrderAbout:
        'Склеює повтори, закриває застаріле, пов’язує інші імена, міняє «завтра» на дати, несе минуле в історію і перераховує важливість.',
    partDay: 'Підсумок дня',
    partDayAbout: 'Пише короткий підсумок для дому і запис у щоденник персонажа, який говорив, його голосом.',
    workLessons: 'Уроки робіт',
    workLessonsDefault: 'Типово вимкнені.',
    workLessonsAbout:
        'Вночі читає, що було в робочих папках за день, і пропонує уроки: як тут запускають тести, де пастка, що поправила людина. Вранці їх приймають або відхиляють у розділі «За ніч».',
    senseLessons: 'Чуття вчиться',
    senseLessonsDefault: 'Типово вимкнено.',
    senseLessonsAbout:
        'Вночі шукає в журналі подій, де ви поправили «Чуття» і вікно розмови, і пропонує приклади та зсуви порогів. Приймають їх у «Налаштування → Чуття».',
    senseGroup: (n: number) => `Чуття вчиться · ${n}`,
    senseAbout: 'Знайдене йде в справу, лише коли його прийнято в «Налаштування → Чуття» (або там увімкнено «Застосовувати самій»).',
    senseStates: {
        proposed: 'чекає рішення',
        applied: 'у справі',
        rejected: 'відхилено',
        removed: 'прибрано',
        reset: 'повернено як було',
        rolled_back: 'відкачено',
        gone: 'більше не зберігається',
    },
    senseWindow: 'вікно',
    nextStepShort: 'Висновки, уроки персонажів і плани на завтра з’являться наступним кроком.',
};

export default words;

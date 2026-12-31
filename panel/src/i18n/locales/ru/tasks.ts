// Тексты: «Задачи» (screens/tasks.tsx, screens/task-pane.tsx, screens/task-row.tsx, screens/timed.tsx;
// docs/plans/task-threads.md, раздел 10): список, открытая задача, её строка в чате, «По расписанию».

import { plural } from '../../format';

const steps = (count: number) => `${count} ${plural(count, { one: 'шаг', few: 'шага', many: 'шагов', other: 'шага' })}`;
const messages = (count: number) => `${count} ${plural(count, { one: 'сообщение', few: 'сообщения', many: 'сообщений', other: 'сообщения' })}`;
const results = (count: number) => `${count} ${plural(count, { one: 'результат', few: 'результата', many: 'результатов', other: 'результата' })}`;
const tasks = (count: number) => `${count} ${plural(count, { one: 'задача', few: 'задачи', many: 'задач', other: 'задачи' })}`;

export default {
    // Вкладки места.
    tabs: 'Разделы задач',
    tabTasks: 'Задачи',
    tabResults: 'Результаты',
    tabTimed: 'По расписанию',

    states: {
        asking: 'Ждёт вас',
        going: 'Идёт',
        queued: 'В очереди',
        paused: 'На паузе',
        done: 'Готово',
        failed: 'Не получилось',
        stopped: 'Остановлено',
        unfinished: 'Не доделано',
        toCheck: 'Готово к проверке',
        checked: 'Выполнено',
    },

    // Одна живая строка ответа и задачи (docs/plans/chat-flow.md, раздел 1): что делается сейчас. Вид без своих слов
    // читается как `other`, долгий — как `long`.
    doing: {
        think: 'Думаю',
        search: 'Ищу в интернете',
        fetch: (site: string) => `Читаю ${site}`,
        page: 'Читаю страницу',
        read: 'Смотрю файлы',
        edit: 'Готовлю файл',
        execute: 'Считаю и проверяю',
        connection: (name: string) => `Смотрю: ${name}`,
        plan: 'Составляю план',
        write: 'Пишу ответ',
        other: 'Работаю над этим',
        long: 'Мне нужно время',
    },

    // Группы списка.
    groups: { waits: 'Ждёт вас', check: 'Готово к проверке', goes: 'Идёт', today: 'Готово сегодня' },
    canDo: 'Могу сделать',
    list: 'Список задач',
    empty: 'Задач пока нет. Поручите первую здесь или скажите в чате.',
    emptyPlain: 'Здесь пока пусто.',
    emptyProject: 'В этом проекте задач пока нет.',
    later: 'Показать раньше',
    all: 'Все',
    allOf: (what: string) => `Все: ${what.toLowerCase()}`,
    fresh: 'Есть новое',

    // Строка задачи.
    pause: 'Поставить на паузу',
    resume: 'Продолжить',
    stop: 'Остановить',
    cancel: 'Отменить',
    again: 'Ещё раз',
    check: 'Выполнено',
    uncheck: 'Вернуть на проверку',
    moreToCheck: (count: number) => `Ещё ${count}`,
    said: (count: number) => `${messages(count)} в задаче`,

    // Путь запуска ScreenWave: карточка в чате (screens/run-path.tsx, docs/plans/screen-path.md).
    path: {
        label: (name: string, title: string) => `${name}: ${title}`,
        show: 'Показать путь',
        hide: 'Свернуть',
        openTask: 'Открыть задачу',
        acts: (count: number) => `${count} ${plural(count, { one: 'действие', few: 'действия', many: 'действий', other: 'действия' })}`,
        steps,
        stage: { pending: 'Впереди', working: 'Идёт', done: 'Готово', skipped: 'Пропущено', left: 'Не сделано' },
        yours: 'от вас',
        start: 'Начало',
        noPlan: 'Шаги',
        earlier: (count: number) => `Ещё ${steps(count)} раньше`,
        cut: (count: number) => `Не сохранилось из середины: ${steps(count)}`,
        kinds: {
            think: 'Думает, что дальше',
            look: 'Смотрит на экран',
            act: 'Действует на экране',
            type: 'Печатает текст',
            open: 'Открывает приложение',
            guard: 'Опасное нажатие остановлено',
            ask: 'Спрашивает',
            said: 'Ваши слова',
            pause: 'На паузе',
            resume: 'Продолжает',
        },
        guarded: (button: string) => `Остановлено опасное нажатие: «${button}»`,
        mouse: 'Вы взяли мышь',
        failed: 'Не вышло',
        replies: { yes: 'Да', no: 'Нет' },
        noReply: 'Без ответа',
        unread: 'Шаги не прочитались.',
        retry: 'Прочитать ещё раз',
    },

    // «Поручить задачу» на месте.
    add: 'Поручить задачу',
    addDo: 'Поручить',
    addWhere: 'В каком чате',
    addWho: 'Кто сделает',
    addAnyone: 'Любой агент',
    addAnyoneNote: 'Выберется сам',
    notReady: 'Не готов',
    addFolder: 'Рабочая папка',
    addNoFolder: 'Без папки',
    addFolderNote: 'Папка с кодом на этом компьютере. Агент работает в своей копии, ваши файлы не меняются.',
    addFolderNote__mac: 'Папка с кодом на этом Маке. Агент работает в своей копии, ваши файлы не меняются.',
    addFolders: 'Настроить папки',
    addNoFiles: 'В рабочую папку задача уходит без файлов.',
    addAtOnceNote: 'Агент сразу берётся за работу',
    addReviewNote: 'Готовое проверит вторая модель',
    addPlanNote: 'Сначала план и ваше «да»',

    // Открытая задача.
    pane: 'Открытая задача',
    width: 'Ширина задачи',
    choose: 'Выберите задачу слева',
    gone: 'Этой задачи больше нет.',
    noTalk: 'Эту задачу попросил другой человек. Её разговор видит только он.',
    noLines: 'Разговора в этой задаче ещё не было.',
    previous: 'Предыдущая',
    next: 'Следующая',
    nth: (at: number, of: number) => `${at} из ${of}`,
    close: 'Закрыть',
    planOf: (done: number, total: number) => `${done} из ${total}`,
    plan: 'План',
    planLabel: (done: number, total: number) => `План: готово ${done} из ${total}`,
    goesFor: (time: string) => `идёт ${time}`,
    tookFor: (time: string) => `шла ${time}`,
    results: 'Результаты задачи',
    openChat: (title: string) => `Открыть чат: ${title}`,
    rename: 'Переименовать',
    name: 'Название задачи',
    move: 'Перенести',
    moveTitle: 'Куда перенести задачу',
    promote: 'Сделать проектом',
    details: 'Подробности',
    delete: 'Удалить',
    deleteTitle: (title: string) => `Удалить задачу «${title}»?`,
    deleteAsk: (count: number) =>
        count > 0 ? `Удалятся её разговор и ${results(count)}. Файлы в ваших папках останутся.` : 'Её разговор удалится. Файлы в ваших папках останутся.',
    projectHolds: (taskCount: number, resultCount: number) =>
        [taskCount > 0 ? tasks(taskCount) : '', resultCount > 0 ? results(resultCount) : ''].filter(Boolean).join(' и '),
    deleteProjectAsk: (holds: string) => `Удалятся его разговор и всё, что в нём: ${holds}. Папка проекта останется в «Папках».`,

    // Разговор задачи.
    say: 'Ответить в задаче',
    sayLabel: (title: string) => `Сказать по задаче «${title}»`,
    earlier: (stepCount: number, saidCount: number) => `Раньше: ${[stepCount > 0 ? steps(stepCount) : '', saidCount > 0 ? messages(saidCount) : ''].filter(Boolean).join(' и ')}`,
    foldStart: 'Свернуть начало',
    give: 'Передать агенту',
    make: 'Сделать задачей',
    makeSub: 'Агент возьмётся за эту просьбу',
    moreSaid: 'Ещё о сообщении',

    // «Могу сделать».
    offer: (when: string) => `Предложение, ${when}`,
    offerFrom: (app: string) => `от «${app}»`,
    offerSays: (chat: string) => `Напишу в «${chat}»`,
    offerStart: 'Начать',

    // «По расписанию».
    timedList: 'Поручения по расписанию',
    timedEmpty: 'Регулярных поручений пока нет. Скажите, что делать и когда.',
    timedChoose: 'Выберите поручение слева',
    timedAdd: 'Что делать и когда',
    timedAddLabel: 'Новое поручение по расписанию',
    timedSay: 'Что поменять в этом поручении',
    timedAbout: (title: string, words: string) => `Поручение «${title}»: ${words}`,
    timedRun: 'Запустить сейчас',
    timedOff: 'Поставить на паузу',
    timedOn: 'Включить',
    timedPaused: 'На паузе',
    timedNext: (when: string) => `следующий раз ${when}`,
    timedLast: 'Последний результат',
    timedRuns: 'Как проходило',
    timedNever: 'Ещё ни разу не запускалось.',
    timedNothing: 'Рассказать было нечего',
    timedNothingWhy: (why: string) => `Рассказать было нечего: ${why}`,
    timedStarted: 'Запущено.',
    timedDeleteTitle: (title: string) => `Удалить поручение «${title}»?`,
    timedDeleteAsk: 'Оно больше не будет запускаться. То, что уже сделано, останется в «Задачах».',
    timedGone: 'Этого поручения больше нет.',
    timedCan: 'Можно делать регулярно',
    timedTake: 'Включить',
};

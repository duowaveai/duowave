// Доска «Проекты» (screens/projects.tsx, screens/project-card.tsx; docs/plans/projects-board.md): строки проектов и
// задач, полоса над разговором, развёрнутая карточка, «Результаты». Слова строк и шагов — агентов и хаба.

import { plural } from '../../format';

const files = (count: number) => plural(count, { one: 'файл', few: 'файла', many: 'файлов', other: 'файла' });
const count = (done?: number, total?: number) => (total ? ` · ${done ?? 0} из ${total}` : '');

export default {
    // Строки списка (L1, L2) и полоса (S1).
    tasks: 'Задачи',
    asking: (done?: number, total?: number) => `Ждёт вас${count(done, total)}`,
    answers: (name: string, done?: number, total?: number) => `Отвечает ${name}${count(done, total)}`,
    working: (done?: number, total?: number) => `Идёт${count(done, total)}`,
    paused: (done?: number, total?: number) => `Пауза${count(done, total)}`,
    done: (done?: number, total?: number) => `Готово${count(done, total)}`,
    failed: (done?: number, total?: number) => `Не вышло${count(done, total)}`,
    stopped: (done?: number, total?: number) => `Остановлено${count(done, total)}`,
    queued: 'В очереди',
    quiet: 'Пока ничего не идёт',
    more: (count: number) => `ещё ${count}`,
    shared: 'Общий проект',
    // Карточка (C1–C8).
    unfold: 'Развернуть',
    fold: 'Свернуть',
    pause: 'Пауза',
    resume: 'Продолжить',
    start: 'Начать',
    stop: 'Остановить',
    whoLeads: 'Кто ведёт',
    leaderAway: 'не на связи',
    doneSoFar: 'Что уже сделано',
    noPlan: 'Агент не дал план. Здесь строка того, что он делает сейчас.',
    planWaits: 'Ждёт вашего «да» на весь план',
    entryWorking: 'идёт…',
    entryWaits: 'ждёт вас',
    entrySkipped: 'пропущено',
    entryYours: 'от вас',
    stepOf: (done: number, total: number) => `${done} из ${total}`,
    openWork: 'Открыть работу',
    steps: 'Шаги',
    // Имя — как есть («Простой агент», «Claude Code»): фраза берёт его целиком, не склоняя (ручная проверка 11.12).
    handTitle: (name: string) => `Работу поведёт «${name}»?`,
    handText: 'Продолжит с того же места.',
    hand: 'Передать',
    handNo: 'Не надо',
    // Строка правил (C7, §5).
    ruleSend: 'Спрашивать перед отправкой и оплатой',
    rulePublish: 'Спрашивать перед отправкой кода',
    ruleAloud: 'Напоминать вслух',
    ruleSendBy: (name: string) => `Отправку и оплату подтверждает ${name}`,
    rulePublishBy: (name: string) => `Отправку кода подтверждает ${name}`,
    allRules: 'Все правила',
    ruleOffTitle: 'Выключить вопрос?',
    ruleOffSend: 'В этом проекте агент будет отправлять и оплачивать без вопроса.',
    ruleOffPublish: 'В этом проекте агент будет отправлять код без вопроса.',
    ruleOff: 'Выключить',
    ruleKeep: 'Оставить',
    ruleAdminOnly: 'Выключить вопрос может только администратор.',
    // «Результаты» (R1).
    results: 'Результаты',
    soFar: 'Что уже сделано',
    week: 'Неделя',
    projectCap: 'Проект',
    resultsEmpty: 'Пока ничего. Что сделает работа, появится здесь.',
    openOutput: (count: number) => `Открыть папку · ${count} ${files(count)}`,
    madeBy: (work: string) => `Сделала работа «${work}»`,
    workMore: 'Ещё о работе',
    // Задача.
    promote: 'Сделать проектом',
    taskCap: 'Задача',
    // Поля проекта.
    sub: 'Описание',
    subPlaceholder: '14–18 мая · двое',
    makeShared: 'Сделать общим',
    makeOwn: 'Сделать своим',
    sharedAsk: 'Все в доме увидят его разговор, папку и работы.',
    ownAsk: 'Проект снова будет виден только вам.',
    workFolder: 'Папка с кодом',
    workFolderAbout: 'Если проект связан с кодом, выберите его рабочую папку. Все задачи проекта агент будет делать в ней.',
    workFolderNone: 'Без папки',
    send: 'Отправить',
    boardEmpty: 'Здесь видно всё, что сейчас в работе. Скажите, что сделать, или начните проект.',
    loadingCard: 'Читаю карточку…',
    cardProblem: 'Карточка не прочиталась.',
};

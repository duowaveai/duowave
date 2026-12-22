// Тексты: kit/* (набор компонентов одного интерфейса, docs/plans/one-interface.md, этап 1).
import { plural } from '../../format';

const things = (n: number) => `${n === 1 ? 'Одно' : n} ${plural(n, { one: 'дело', few: 'дела', many: 'дел', other: 'дела' })}`;
const waits = (n: number) => plural(n, { one: 'ждёт', few: 'ждут', many: 'ждут', other: 'ждут' });
const runs = (n: number) => plural(n, { one: 'идёт', few: 'идут', many: 'идут', other: 'идут' });

export default {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waits(waiting)} вас`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'одно' : running) : things(running)} ${runs(running)}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Быстрые настройки` : `${name}. Быстрые настройки`;
    },
    waitingWord: (n: number) => `${waits(n)} вас`,
    runningWords: (n: number) => `${n} ${runs(n)}`,
    // Чип под именем (docs/plans/landing-chat-tasks.md, §9): шаг одной работы, нажатие ведёт к ней в чат.
    stepGo: (step: string) => `Идёт: ${step} Показать в чате`,
    waitingGo: (n: number) => `${things(n)} ${waits(n)} вас. Показать в чате`,
    backTo: (label: string) => `Назад: ${label}`,
    close: 'Закрыть',
    more: 'Ещё',
    // Страница набора в слое разработчика: сверить части с досками холста.
    page: {
        title: 'Набор компонентов',
        lead: 'Каждая часть нарисована по доскам холста «Один интерфейс DuoWave». Сверяйте с ними.',
        buttons: 'Кнопки',
        dark: 'Сохранить',
        plain: 'Отменить',
        outline: 'Поправить',
        danger: 'Отключить',
        busy: 'Сохраняю',
        switches: 'Переключатели и выбор',
        rows: 'Строки',
        rowTitle: 'Слух',
        rowSub: 'Распознаёт речь на этом компьютере',
        works: 'работает',
        toggleTitle: 'Не давать компьютеру засыпать',
        toggleSub: 'Агент доделывает работы, пока вас нет. Экран может гаснуть.',
        fields: 'Поля',
        fieldLabel: 'Подпись сообщений',
        search: 'Найти подключение',
        cards: 'Карточки',
        cardTitle: 'Новости про Linux 6.18',
        cardSub: 'Агент читает источники: 4 из 6',
        stop: 'Стоп',
        progress: 'Прочитано источников',
        board: 'Доска проектов',
        boardPlan: [
            { text: 'Найти прямые рейсы на утро', state: 'done' as const },
            { text: 'Тихий отель у моря', state: 'working' as const },
            { text: 'Столик на первый вечер', state: 'pending' as const },
            { text: 'Забронировать и оплатить', state: 'pending' as const },
        ],
        boardLead: 'ДиВи',
        boardPerson: 'Лена',
        windows: 'Окна',
        openWindow: 'Открыть окно',
        openConfirm: 'Спросить',
        windowTitle: 'Telegram',
        windowAbout: 'на связи',
        innerTitle: 'Кому писать',
        innerOpen: 'Открыть окно из окна',
        confirmTitle: 'Отключить Telegram?',
        confirmText: 'DuoWave перестанет писать вам и принимать задания оттуда. Подключить можно снова в любой момент.',
        chips: ['Обычный', 'Короче', 'Подробнее', 'С шутками', 'Строже'],
        segments: ['Стол', 'Список', 'Каталог'],
        filters: ['Все', 'На столе', 'Сделано вами'],
        chip: 'виджет',
    },
};

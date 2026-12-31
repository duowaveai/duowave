// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Одна' : n} ${plural(n, { one: 'справа', few: 'справи', many: 'справ', other: 'справи' })}`;
const waits = (n: number) => plural(n, { one: 'чекає', few: 'чекають', many: 'чекають', other: 'чекають' });
const runs = (n: number) => plural(n, { one: 'йде', few: 'йдуть', many: 'йдуть', other: 'йдуть' });

const uk: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waits(waiting)} на вас`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'одна' : running) : things(running)} ${runs(running)}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Швидкі налаштування` : `${name}. Швидкі налаштування`;
    },
    waitingWord: (n: number) => `${waits(n)} на вас`,
    runningWords: (n: number) => `${n} ${runs(n)}`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Додатково',
    foldChanged: (n: number) => `Змінено: ${n}`,
    backTo: (label: string) => `Назад: ${label}`,
    close: 'Закрити',
    more: 'Ще',
    page: {
        title: 'Набір компонентів',
        lead: 'Кожна частина намальована за дошками полотна «Один інтерфейс DuoWave». Звертайтеся з ними.',
        buttons: 'Кнопки',
        dark: 'Зберегти',
        plain: 'Скасувати',
        outline: 'Виправити',
        danger: 'Вимкнути',
        busy: 'Зберігаю',
        switches: 'Перемикачі та вибір',
        rows: 'Рядки',
        rowTitle: 'Слух',
        rowSub: 'Розпізнає мовлення на цьому комп’ютері',
        rowSub__mac: 'Розпізнає мовлення на цьому Mac',
        works: 'працює',
        toggleTitle: 'Не давати комп’ютеру засинати',
        toggleSub: 'Агент доробляє справи, поки вас немає. Екран може згаснути.',
        fields: 'Поля',
        fieldLabel: 'Підпис повідомлень',
        search: 'Знайти зв’язок',
        cards: 'Картки',
        cardTitle: 'Новини про Linux 6.18',
        cardSub: 'Агент читає джерела: 4 із 6',
        stop: 'Стоп',
        progress: 'Прочитано джерел',
        board: 'Дошка проєктів',
        boardPlan: [
            { text: 'Знайти прямі рейси на ранок', state: 'done' as const },
            { text: 'Тихий готель біля моря', state: 'working' as const },
            { text: 'Столик на перший вечір', state: 'pending' as const },
            { text: 'Забронювати й оплатити', state: 'pending' as const },
        ],
        boardLead: 'ДіВі',
        boardPerson: 'Лена',
        windows: 'Вікна',
        openWindow: 'Відкрити вікно',
        openConfirm: 'Запитати',
        windowTitle: 'Telegram',
        windowAbout: 'на зв’язку',
        innerTitle: 'Кому писати',
        innerOpen: 'Відкрити вікно з вікна',
        confirmTitle: 'Вимкнути Telegram?',
        confirmText: 'DuoWave перестане писати вам і брати завдання звідти. Підключити його можна знову будь-коли.',
        chips: ['Звичайний', 'Коротше', 'Детальніше', 'З жартами', 'Суворіше'],
        segments: ['Головний екран', 'Список', 'Каталог'],
        filters: ['Усі', 'На головному екрані', 'Зроблено вами'],
        chip: 'віджет',
    },
};

export default uk;

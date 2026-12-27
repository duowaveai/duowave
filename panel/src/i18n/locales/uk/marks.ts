// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Позначити',
    ready: 'Готово',
    title: 'Позначки',
    startOn: (title) => `Позначити в «${title}»`,
    empty: 'Покажіть місце у файлі й напишіть, що з ним зробити. Позначки зберуться тут.',
    none: 'Позначок немає.',
    waiting: 'Ще не надіслані',
    sent: 'Надіслані',
    count: (count) => `${count} ${plural(count, { one: 'позначка', few: 'позначки', many: 'позначок', other: 'позначки' })}`,
    inFiles: (count) => `у ${count} ${plural(count, { one: 'файлі', few: 'файлах', many: 'файлах', other: 'файлу' })}`,
    send: 'Надіслати',
    sendAll: 'Надіслати всі',
    toList: 'До списку',
    drop: (n) => `Прибрати позначку ${n}`,
    more: (count) => `Ще ${count}`,

    // The place.
    mark: (n, words) => (words ? `Позначка ${n}: ${words}` : `Позначка ${n}`),
    fresh: 'Нова позначка',
    page: (page) => `Сторінка ${page}`,
    cell: (cell) => `клітинка ${cell}`,
    cells: (from, to) => `клітинки ${from}–${to}`,
    part: 'Частина сторінки',
    whole: 'Увесь файл',
    all: 'Увесь',
    answerOf: (n) => `Відповідь на запитання ${n}`,
    secondOrWhole: 'Ця секунда або весь файл',
    unpick: 'Прибрати місце',

    // The line.
    show: {
        picture: 'Натисніть на місце фото',
        first: 'Натисніть на місце сторінки',
        pdf: 'Натисніть на місце сторінки',
        page: 'Натисніть на місце сторінки',
        text: 'Виділіть слова або абзац',
        markdown: 'Виділіть слова або абзац',
        document: 'Виділіть слова або абзац',
        message: 'Виділіть слова або абзац',
        table: 'Натисніть на клітинку',
        film: 'Натисніть на кадр або пишіть',
        sound: 'Потягніть по доріжці',
    },
    here: 'Що тут змінити?',
    toWhole: 'Що зробити з усім файлом?',
    change: 'Змінити позначку',
    answer: 'Ваша відповідь',
    noRoom: {
        many: 'За один раз можна надіслати не більше 50 позначок. Надішліть ці й почніть новий список.',
        long: 'Задовго для однієї позначки, можна до 1000 знаків.',
        all: 'У позначках уже забагато тексту. Надішліть ці й почніть новий список.',
    },

    // The track of a film or a sound.
    play: 'Увімкнути',
    pause: 'Пауза',
    track: 'Час',

    // The task that makes them.
    doing: 'Роблю правки',

    // What became of it.
    states: { wait: 'Чекає', done: 'Зроблено', asks: 'Потрібна відповідь', left: 'Не зроблено', said: 'Відповідь у чаті' },
    was: 'Було',
    became: 'Стало',
    compare: 'Порівняти версії',
};

export default words;

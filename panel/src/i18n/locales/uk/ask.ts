// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const uk: PartialTranslation<typeof ru> = {
    title: 'Запитати ШІ',
    aboutStation: 'Та сама модель і ті самі інструменти, що й у динамика, тільки без нього.',
    aboutComputer: 'Та сама розмова, що голосом, тільки текстом і з усіма підключеними серверами.',
    metaModel: 'модель',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · інструментів MCP: ${tools}`,
    unreachable: 'DuoWave не відповідає. Спробуйте ще раз.',
    questionLabel: 'Запитання',
    placeholder: 'Наприклад: що в нас на сьогодні в Todoist?',
    ask: 'Запитати',
    restart: 'Почати заново',
    introStation:
        'Запитайте те, що запитали б у динамика: модель відповість словами і, якщо треба, викличе інструменти підключених серверів. Команди самому динамику тут не виконуються.',
    introComputer:
        'Запитайте те, що запитали б голосом: модель відповість словами і, якщо треба, викличе інструменти підключених серверів. Це та сама розмова, що й через кнопку «Сказати».',
    firstWord: (seconds: string) => `Перше слово за ${seconds} с`,
    outsideText: 'текст з інтернету',
    waitingServer: 'Чекаю на відповідь сервера',

    sheet: {
        allow: 'Дозволити',
        decline: 'Відхилити',
        open: 'Відкрити',
        keep: 'Зберегти в Документи',
        details: 'Докладніше',
        fewer: 'Приховати докладності',
        always: 'Завжди можна',
        alwaysNote: 'Такий крок більше не питатиме.',
        savedHere: 'Збережено на цьому комп’ютері',
        savedHere__mac: 'Збережено на цьому Mac',
        allowed: 'Дозволено',
        declined: 'Відхилено',
        failed: 'Не вийшло',
        noAnswer: 'Відповіді не було',
        later: 'Не зараз',
        putOff: 'Відкладено',
        unfold: (head: string) => `Розгорнути: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Дозволити це можна вдома, у вікні DuoWave.',
        tapOnly: 'Лише натисканням',
        working: 'Надсилаю відповідь…',
    },
};

export default uk;

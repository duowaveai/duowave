// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Діє одразу на всіх пристроях',
    asleep: { mac: 'Подіє, коли Mac прокинеться', computer: 'Подіє, коли комп’ютер прокинеться' },
    screens: 'Діє на всіх ваших екранах',
    each: 'Діє окремо на кожному пристрої',
    own: {
        mac: 'Діє лише на цьому Mac',
        computer: 'Діє лише на цьому комп’ютері',
        speaker: 'Діє лише на цій колонці',
        phone: 'Діє лише на цьому телефоні',
        browser: 'Діє лише в цьому браузері',
    },
    far: {
        mac: 'Змінити можна лише на самому Mac',
        computer: 'Змінити можна лише на самому комп’ютері',
        phone: 'Змінити можна лише на самому телефоні',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Що зміниться',
    when: 'Коли',
    who: 'Хто може змінити',
    kept: 'Де зберігається',
    whatOnly: (name: string) => `Лише ${name}`,
    whatBrowser: 'Лише цей браузер',
    whatScreens: 'Усі ваші екрани. В інших людей удома свої',
    whatEach: 'Той пристрій, чию сторінку ви відкриєте',
    whenOnce: 'Одразу',
    whenAwake: 'Одразу. Якщо пристрій спить, то коли прокинеться',
    whenWakes: { mac: 'Коли Mac прокинеться. До того хаб пам’ятає ваш вибір', computer: 'Коли комп’ютер прокинеться. До того хаб пам’ятає ваш вибір' },
    whoOwner: 'Власник, з будь-якого пристрою',
    whoYou: 'Ви, з будь-якого пристрою',
    whoHere: {
        mac: 'Ви, на самому Mac',
        computer: 'Ви, на самому комп’ютері',
        phone: 'Ви, на самому телефоні',
        browser: 'Ви, у самому браузері',
    },
    whoEach: 'Ви для свого комп’ютера й телефона, власник для колонки',
    keptHub: 'На хабі',
    keptHubOn: (name: string) => `На хабі, зараз це ${name}`,
    keptHere: {
        mac: 'На цьому Mac',
        computer: 'На цьому комп’ютері',
        phone: 'На цьому телефоні',
        browser: 'У цьому браузері',
    },
    keptFar: {
        mac: 'На самому Mac',
        computer: 'На самому комп’ютері',
        phone: 'На самому телефоні',
    },
    keptEach: 'На самому пристрої, а для колонки на хабі',

    // The list of the settings
    groupAll: 'Спільні для всіх пристроїв',
    groupDevices: 'Пристрої',
    add: 'Додати',
    // The search: an app that keeps settings of its own
    apps: 'Додатки',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'хаб',
    lines: {
        here: {
            mac: 'Цей Mac',
            computer: 'Цей комп’ютер',
            speaker: 'Ця колонка',
            phone: 'Цей телефон',
        },
        hereHub: { mac: 'Цей Mac, хаб', computer: 'Цей комп’ютер, хаб' },
        hereHelps: { mac: 'Цей Mac, допомагає хабу', computer: 'Цей комп’ютер, допомагає хабу' },
        farHub: 'Хаб, зберігає налаштування',
        farHelps: 'Turbo, допомагає хабу',
        farPhone: 'Чат, голос і налаштування',
        hears: 'Чує та відповідає',
        relay: 'Відкриває панель із будь-якої мережі',
    },
    // The dot of a device that sleeps or does not answer
    away: 'не на зв’язку',
    online: 'на зв’язку',
};

export default words;

// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const words: PartialTranslation<typeof ru> = {
    title: (name: string) => `На колонці «${name}» уже працює DuoWave`,
    about: 'Колонка відповідає сама, навіть коли компʼютер спить. Цей компʼютер може допомагати їй, поки ввімкнений: розпізнавати мовлення, озвучувати відповіді, брати на себе важкі завдання, зберігати копії налаштувань. Перенести DuoWave на компʼютер можна пізніше: «Налаштування» → «Пристрої» → «Який пристрій головний».',
    help: 'Компʼютер як Turbo для колонки',
    moreStations: (names: string) => `Інші колонки з DuoWave: ${names}.`,
};

export default words;

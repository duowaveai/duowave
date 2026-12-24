// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Ще',
    moreCount: (n: number) => `Ще ${n}`,
    moreApps: 'Ще додатки',
    fold: 'Згорнути',
    pageComes: 'Додаток завантажується',
    pageAway: 'Хаб не відповідає. Сторінка відкриється, коли він повернеться.',
    title: 'Додатки в меню',
    setup: 'Що показувати ліворуч і внизу',
    tune: 'Налаштувати',
    side: 'Ліворуч',
    dock: 'Внизу',
    inSide: (app: string) => `${app}, ліворуч`,
    inDock: (app: string) => `${app}, внизу`,
    drag: 'Перетягніть, щоб переставити',
    move: (app: string) => `${app}: переставляйте стрілками вгору й униз`,
    moved: (app: string, at: number, of: number) => `${app}: місце ${at} з ${of}`,
    under: 'під «Ще»',
    sideNote: 'Коли додатків більше шести, видно перші п’ять, решта розгортаються.',
    dockNote: (n: number) => `Внизу цього екрана є місце для ${n} ${plural(n, { one: 'додатка', few: 'додатків', many: 'додатків', other: 'додатка' })}. Якщо вибрати більше, останньою стане кнопка «Ще».`,
    dockEverywhere: 'На комп’ютері вміщаються чотири додатки, на телефоні два. Решта переходять під «Ще».',
    appsCome: 'Додатки завантажуються',
    away: 'Хаб не відповідає. Меню можна буде налаштувати, коли він повернеться.',
    none: 'Тут з’являться додатки, які мають власну сторінку.',
    newApps: 'Нові додатки',
    after: 'Після встановлення ставити',
    afterAbout: 'Лише додатки з власною сторінкою',
    afterAsks: 'Як просить додаток',
    afterSide: 'Ліворуч',
    afterNone: 'Нікуди',
    where: 'Де показувати',
    whereSide: 'Ліворуч у списку',
    whereDock: 'Внизу',
    whole: 'Усі додатки в меню',
    news: (n: number) => `${n} ${plural(n, { one: 'нове', few: 'нових', many: 'нових', other: 'нових' })}`,
    hasNews: 'Є нове',
    showNews: 'Показувати число',
    showNewsAbout: 'Скільки нового в додатку',
    newsOf: (app: string) => `${app}, кількість нового`,
};

export default words;

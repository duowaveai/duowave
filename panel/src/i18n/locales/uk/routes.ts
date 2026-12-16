// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const uk: PartialTranslation<typeof ru> = {
    whoAnswers: 'Хто відповідає',
    pillOwn: 'свій',
    pillOwnYandex: 'свій + колонка',
    pillYandex: 'Колонка',
    pillYandexOwn: 'Колонка + свій',
    pillOff: 'вимк',
    noteOwn: 'відповідає лише наш код',
    noteOwnYandex: 'спершу наш, а незнайоме підхопить колонка',
    noteYandex: 'віддаємо колонці повністю',
    noteOff: 'ніхто: запит потрапить у «Поки не вміємо»',
    waitingGateway: 'Чекаємо на хаб…',
    search: 'Пошук',
    searchLabel: 'Пошук за можливостями',
    changeSuffix: ', змінити',
    served: (mine: number, yandex: number) => `нами ${mine}, колонкою ${yandex}`,
    noRequests: 'запитів ще не було',
    noOwnImplementation: 'власної реалізації немає',
    nothingFound: 'Нічого не знайдено.',
    relayNote: 'Зараз режим «Колонка»: це запрацює в режимах «Колонка + ваш ШІ» і «Ваш ШІ». ',
    ownNote: 'Зараз «Ваш ШІ»: кроки «Колонка» пропускаються, а в «Колонка + ваш ШІ» вони працюють як є. ',
    mayEditNote: 'Торкніться рядка, щоб вибрати, хто відповідає. Вибір діє одразу, без перезапуску. ',
    adminOnlyNote: 'Вибирати, хто відповідає, може лише адміністратор. ',
    envDefault: 'ROUTES у .env лишається стандартом для нової бази.',
    envChanged: ' Зараз дійсні зміни з панелі. ',
    envIsDefault: ' Зараз діє стандарт. ',
    count: (n: number) => `${n} ${plural(n, { one: 'можливість', few: 'можливості', many: 'можливостей', other: 'можливості' })}.`,
    sheetLabel: (title: string) => `Хто відповідає: ${title}`,
    close: 'Закрити',
    withoutYandexInOwn: 'У «Ваш ШІ» колонка не відповідає.',
    willBecome: (to: string, from: string) => `Стане «${to}» замість «${from}»`,
    applying: 'Застосовуємо…',
    apply: 'Застосувати',
    cancel: 'Скасувати',
    adminOnly: 'Вибирати, хто відповідає, може лише адміністратор.',
};

export default uk;

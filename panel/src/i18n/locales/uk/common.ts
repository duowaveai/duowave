// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const uk: PartialTranslation<typeof ru> = {
    save: 'Зберегти',
    cancel: 'Скасувати',
    close: 'Закрити',
    delete: 'Видалити',
    remove: 'Прибрати',
    add: 'Додати',
    edit: 'Редагувати',
    retry: 'Ще раз',
    back: 'Назад',
    next: 'Далі',
    done: 'Готово',
    yes: 'Так',
    no: 'Ні',
    ok: 'Гаразд',
    on: 'Увімкнено',
    off: 'Вимкнено',
    enable: 'Увімкнути',
    disable: 'Вимкнути',
    loading: 'Завантаження…',
    wait: 'Зачекайте…',
    saved: 'Збережено',
    error: 'Помилка',
    errorCode: (status: number) => `Помилка ${status}`,
    gatewayUnavailable: 'Хаб недоступний — спробуйте ще раз.',
    notFromGateway: 'Файл не з хаба',
    stationAnswersAgain: 'Колонка знову відповідає — спробуйте ще раз.',
    more: 'Більше',
    show: 'Показати',
    hide: 'Приховати',
    open: 'Відкрити',
    copy: 'Копіювати',
    copied: 'Скопійовано',
    search: 'Пошук',
    nothingFound: 'Нічого не знайдено',
    language: 'Мова',
    minutes: (n: number) => `${n} ${plural(n, { one: 'хвилина', few: 'хвилини', many: 'хвилин', other: 'хвилини' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'секунда', few: 'секунди', many: 'секунд', other: 'секунди' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'година', few: 'години', many: 'годин', other: 'години' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'день', few: 'дні', many: 'днів', other: 'дні' })}`,
};

export default uk;

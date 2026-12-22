// «Сейчас» (screens/now.tsx; docs/plans/onboarding-computer.md, часть I): главная карточка стола компьютера без колонки
// и тот же список во весь экран. Разделы и карточки присылает хаб (лента клиента): их слова — его.

import { plural } from '../../format';

export default {
    title: 'Сейчас',
    view: 'Как показать',
    desk: 'Стол',
    list: 'Список',
    loading: 'Читаю, что сейчас идёт…',
    unavailable: 'Лента «Сейчас» не прочиталась.',
    nothing: 'Пока ничего не идёт и ничего не ждёт вас.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `Ждёт вас ${asking} ${plural(asking, { one: 'работа', few: 'работы', many: 'работ', other: 'работы' })}, идёт ${going}.`
            : going > 0
              ? `Идёт ${going} ${plural(going, { one: 'работа', few: 'работы', many: 'работ', other: 'работы' })}.`
              : 'Сейчас ничего не идёт.',
    all: 'Весь список',
    hintsLead: 'Скажите, например:',
    toolsHint: 'Подключите свои ИИ-инструменты, и их работы появятся здесь. Это в окне «Мои», за значком куба вверху справа.',
    toolsOpen: 'Подключить',
};

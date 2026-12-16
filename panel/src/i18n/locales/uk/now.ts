// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const words: PartialTranslation<typeof ru> = {
    title: 'Зараз',
    view: 'Як показувати',
    desk: 'Головний екран',
    list: 'Список',
    loading: 'Читаю, що зараз відбувається…',
    unavailable: 'Стрічка «Зараз» не завантажилася.',
    nothing: 'Поки нічого не відбувається, і ніщо вас не чекає.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'робота чекає' : (asking % 10 >= 2 && asking % 10 <= 4 && !(asking % 100 >= 12 && asking % 100 <= 14)) ? 'роботи чекають' : 'робіт чекають'} на вас, ${going} ${going === 1 ? 'триває' : 'тривають'}.`
            : going > 0
              ? `${going} ${going === 1 ? 'робота триває' : 'роботи тривають'}.`
              : 'Зараз нічого не відбувається.',
    all: 'Весь список',
    hintsLead: 'Скажіть, наприклад:',
    toolsHint: 'Підключіть свої ІІ-інструменти, і їхні роботи з\'являться тут. Це в «Додатках», на вкладці «Зв\'язки».',
    toolsOpen: 'Підключити',
};

export default words;

// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const uk: PartialTranslation<typeof ru> = {
    title: 'Хмарні голоси',
    forApps: 'для додатків',
    intro: 'Додатки озвучують репліки голосами комп’ютера, а з ключем — і хмарними. Текст реплік іде постачальнику й витрачає ваш тариф, тому кожен додаток спершу питає вашої «згоди».',
    keySet: (hint: string) => `ключ …${hint}`,
    noKey: 'ключа немає',
    cloud: 'хмара',
    paid: 'платно',
    connected: 'під’єднано',
    check: 'Перевірити',
    works: (voices: number) => `Працює. Голосів: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `Залишилось ${left} ${unit} із ${limit}${tier ? `, тариф ${tier}` : ''}`,
    newKey: 'Новий ключ',
    keyOf: (title: string) => `Ключ ${title}`,
    save: 'Зберегти',
    removeKey: 'Прибрати ключ',
    whereKey: 'Де взяти ключ',
    keyByPeople: 'Ключ вставляє людина з правом на під’єднання.',
    removeTitle: (title: string) => `Прибрати ключ ${title}?`,
    removeText: 'Додатки перестануть говорити його голосами.',
    remove: 'Прибрати',
    removed: 'Ключ прибрано.',
};

export default uk;

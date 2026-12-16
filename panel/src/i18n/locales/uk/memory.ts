// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const uk: PartialTranslation<typeof ru> = {
    pressureNormal: 'пам’яті достатньо',
    pressureWarn: 'мало пам’яті',
    pressureCritical: 'дуже мало пам’яті',
    segSystem: 'Система і колонка',
    segGateway: 'DuoWave',
    segPlugins: 'Додатки',
    segFree: 'Вільно',
    title: 'Ресурси динамика',
    segLine: (label: string, mb: number) => `${label} · ${mb} МБ`,
    budget: (budget: number, reserve: number) =>
        `Додатки отримують ${budget} МБ пам’яті. Додаток займає свою частку, лише поки він завантажений. Неактивні вивантажуються й звільняють пам’ять. Система й колонка тримають запас у ${reserve} МБ.`,
    actionWarn: ' Коли пам’яті дуже мало, додатки не вимикаються, панель лише попереджає.',
    actionOff: ' Коли пам’яті дуже мало, останній увімкнений із завантажених додатків вимикається сам.',
    disk: (free: number, packages: number, reserve: number) =>
        `Сховище: вільно ${free} МБ, додатки займають ${packages} МБ, ще ${reserve} МБ залишено на оновлення DuoWave.`,
    pictures: (used: string, limit: string | null) => `Зображення додатків: ${used} МБ${limit ? ` із ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `пам’ять ${used} із ${budget} МБ`,
    lineBudget: (budget: number) => `лиміт пам’яті ${budget} МБ`,
    lineCalls: (n: number) => `викликів ${n}`,
    lineErrors: (n: number) => `помилок ${n}`,
};

export default uk;

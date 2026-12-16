// French: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const fr: PartialTranslation<typeof ru> = {
    pressureNormal: 'la mémoire est suffisante',
    pressureWarn: 'la mémoire est faible',
    pressureCritical: 'la mémoire est très faible',
    segSystem: 'Système et enceinte',
    segGateway: 'DuoWave',
    segPlugins: 'Applications',
    segFree: 'Libre',
    title: 'Ressources de l’enceinte',
    segLine: (label: string, mb: number) => `${label} · ${mb} Mo`,
    budget: (budget: number, reserve: number) =>
        `Les applications disposent de ${budget} Mo de mémoire. Une application n’occupe sa part que lorsqu’elle est chargée. Celles qui sont inactives sont déchargées et libèrent la mémoire. Le système et l’enceinte gardent une réserve de ${reserve} Mo.`,
    actionWarn: ' Quand la mémoire est très faible, les applications ne sont pas coupées, le tableau de bord se contente d’avertir.',
    actionOff: ' Quand la mémoire est très faible, la dernière application chargée activée s’éteint d’elle-même.',
    disk: (free: number, packages: number, reserve: number) =>
        `Stockage : ${free} Mo libres, les applications occupent ${packages} Mo, et ${reserve} Mo de plus sont gardés pour la mise à jour de DuoWave.`,
    pictures: (used: string, limit: string | null) => `Images des applications : ${used} Mo${limit ? ` sur ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `mémoire ${used} sur ${budget} Mo`,
    lineBudget: (budget: number) => `budget mémoire ${budget} Mo`,
    lineCalls: (n: number) => `appels ${n}`,
    lineErrors: (n: number) => `erreurs ${n}`,
};

export default fr;

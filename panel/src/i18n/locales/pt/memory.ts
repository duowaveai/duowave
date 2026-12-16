// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const pt: PartialTranslation<typeof ru> = {
    pressureNormal: 'memória suficiente',
    pressureWarn: 'memória baixa',
    pressureCritical: 'memória muito baixa',
    segSystem: 'Sistema e alto-falante',
    segGateway: 'DuoWave',
    segPlugins: 'Apps',
    segFree: 'Livre',
    title: 'Recursos do alto-falante',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Os apps recebem ${budget} MB de memória. Um app só ocupa sua parte enquanto está carregado. Os que ficam ociosos são descarregados e liberam memória. O sistema e o alto-falante guardam uma reserva de ${reserve} MB.`,
    actionWarn: ' Quando a memória está muito baixa, os apps não são desligados, o painel só avisa.',
    actionOff: ' Quando a memória está muito baixa, o último app ativado entre os carregados se desliga sozinho.',
    disk: (free: number, packages: number, reserve: number) =>
        `Armazenamento: ${free} MB livres, os apps ocupam ${packages} MB e mais ${reserve} MB ficam guardados para a atualização do DuoWave.`,
    pictures: (used: string, limit: string | null) => `Imagens dos apps: ${used} MB${limit ? ` de ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `memória ${used} de ${budget} MB`,
    lineBudget: (budget: number) => `memória reservada ${budget} MB`,
    lineCalls: (n: number) => `chamadas ${n}`,
    lineErrors: (n: number) => `erros ${n}`,
};

export default pt;

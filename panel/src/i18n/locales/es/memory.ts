// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const es: PartialTranslation<typeof ru> = {
    pressureNormal: 'la memoria es suficiente',
    pressureWarn: 'la memoria es baja',
    pressureCritical: 'la memoria es muy baja',
    segSystem: 'Sistema y altavoz',
    segGateway: 'DuoWave',
    segPlugins: 'Apps',
    segFree: 'Libre',
    title: 'Recursos del altavoz',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Las apps reciben ${budget} MB de memoria. Una app ocupa su parte solo mientras está cargada. Las inactivas se descargan y liberan memoria. El sistema y el altavoz guardan una reserva de ${reserve} MB.`,
    actionWarn: ' Cuando la memoria es muy baja, las apps no se apagan, el panel solo avisa.',
    actionOff: ' Cuando la memoria es muy baja, la última app cargada que se activó se apaga sola.',
    disk: (free: number, packages: number, reserve: number) =>
        `Almacenamiento: ${free} MB libres, las apps ocupan ${packages} MB y se reservan otros ${reserve} MB para la actualización de DuoWave.`,
    pictures: (used: string, limit: string | null) => `Imágenes de apps: ${used} MB${limit ? ` de ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `memoria ${used} de ${budget} MB`,
    lineBudget: (budget: number) => `presupuesto de memoria ${budget} MB`,
    lineCalls: (n: number) => `llamadas ${n}`,
    lineErrors: (n: number) => `errores ${n}`,
};

export default es;

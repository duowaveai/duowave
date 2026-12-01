// Texts: screens/memory.tsx («Speaker resources»).
import type { Translation } from '../../types';
import type ru from '../ru/memory';

const en: Translation<typeof ru> = {
    pressureNormal: 'memory is enough',
    pressureWarn: 'memory is low',
    pressureCritical: 'memory is very low',
    segSystem: 'System and speaker',
    segGateway: 'DuoWave',
    segPlugins: 'Apps',
    segFree: 'Free',
    title: 'Speaker resources',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Apps get ${budget} MB of memory. An app takes its share only while it is loaded. Idle ones are unloaded and free memory. The system and the speaker keep a reserve of ${reserve} MB.`,
    actionWarn: ' When memory is very low, apps are not turned off, the panel only warns.',
    actionOff: ' When memory is very low, the last enabled of the loaded apps turns itself off.',
    disk: (free: number, packages: number, reserve: number) =>
        `Storage: ${free} MB free, apps take ${packages} MB, and ${reserve} MB more is kept for the DuoWave update.`,
    pictures: (used: string, limit: string | null) => `App pictures: ${used} MB${limit ? ` of ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `memory ${used} of ${budget} MB`,
    lineBudget: (budget: number) => `memory budget ${budget} MB`,
    lineCalls: (n: number) => `calls ${n}`,
    lineErrors: (n: number) => `errors ${n}`,
};

export default en;

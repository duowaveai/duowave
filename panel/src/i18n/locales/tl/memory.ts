// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const tl: PartialTranslation<typeof ru> = {
    pressureNormal: 'sapat ang memory',
    pressureWarn: 'mababa ang memory',
    pressureCritical: 'mab na mababa ang memory',
    segSystem: 'System at Speaker',
    segGateway: 'DuoWave',
    segPlugins: 'Mga App',
    segFree: 'Libre',
    title: 'Resources ng Speaker',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `May ${budget} MB ng memory ang mga App. Kinukuha lang ng App ang bahagi nito habang naka-load. Ang mga idle ay ina-unload para magkaroon ng libreng memory. May reserve na ${reserve} MB ang system at ang Speaker.`,
    actionWarn: ' Kapag mab na mababa ang memory, hindi naka-off ang mga App; nagbabala lang ang Panel.',
    actionOff: ' Kapag mab na mababa ang memory, ang huling na-enable na App na naka-load ay mag-o-off nang mag-isa.',
    disk: (free: number, packages: number, reserve: number) =>
        `Storage: ${free} MB ang libre, ${packages} MB ang gamit ng mga App, at ${reserve} MB pang nakareserba para sa update ng DuoWave.`,
    pictures: (used: string, limit: string | null) => `Mga larawan ng App: ${used} MB${limit ? ` sa ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `memory ${used} sa ${budget} MB`,
    lineBudget: (budget: number) => `memory budget ${budget} MB`,
    lineCalls: (n: number) => `${n} calls`,
    lineErrors: (n: number) => `${n} errors`,
};

export default tl;

// German: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const de: PartialTranslation<typeof ru> = {
    pressureNormal: 'Genug Speicher',
    pressureWarn: 'Wenig Speicher',
    pressureCritical: 'Sehr wenig Speicher',
    segSystem: 'System und Lautsprecher',
    segGateway: 'DuoWave',
    segPlugins: 'Apps',
    segFree: 'Frei',
    title: 'Ressourcen des Lautsprechers',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Apps bekommen ${budget} MB Speicher. Eine App belegt ihren Anteil nur, solange sie geladen ist. Inaktive werden entladen und geben Speicher frei. Das System und der Lautsprecher behalten eine Reserve von ${reserve} MB.`,
    actionWarn: ' Bei sehr wenig Speicher werden Apps nicht abgeschaltet, die Steuerzentrale warnt nur.',
    actionOff: ' Bei sehr wenig Speicher schaltet sich die zuletzt aktivierte der geladenen Apps selbst ab.',
    disk: (free: number, packages: number, reserve: number) =>
        `Speicher: ${free} MB frei, Apps belegen ${packages} MB, weitere ${reserve} MB sind für das DuoWave-Update reserviert.`,
    pictures: (used: string, limit: string | null) => `App-Bilder: ${used} MB${limit ? ` von ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `Speicher ${used} von ${budget} MB`,
    lineBudget: (budget: number) => `Speicherbudget ${budget} MB`,
    lineCalls: (n: number) => `Aufrufe ${n}`,
    lineErrors: (n: number) => `Fehler ${n}`,
};

export default de;

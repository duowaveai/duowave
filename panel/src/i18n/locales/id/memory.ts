// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const id: PartialTranslation<typeof ru> = {
    pressureNormal: 'ingatan cukup',
    pressureWarn: 'ingatan sedikit',
    pressureCritical: 'ingatan sangat sedikit',
    segSystem: 'Sistem dan speaker',
    segGateway: 'DuoWave',
    segPlugins: 'Aplikasi',
    segFree: 'Kosong',
    title: 'Sumber daya speaker',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Aplikasi mendapat ${budget} MB ingatan. Aplikasi memakai bagiannya hanya saat dimuat. Yang menganggur dibongkar dan mengosongkan ingatan. Sistem dan speaker menyimpan cadangan ${reserve} MB.`,
    actionWarn: ' Saat ingatan sangat sedikit, aplikasi tidak dimatikan, panel hanya memberi peringatan.',
    actionOff: ' Saat ingatan sangat sedikit, aplikasi yang terakhir diaktifkan di antara yang dimuat akan mematikan dirinya sendiri.',
    disk: (free: number, packages: number, reserve: number) =>
        `Penyimpanan: ${free} MB kosong, aplikasi memakai ${packages} MB, dan ${reserve} MB lagi disisakan untuk pembaruan DuoWave.`,
    pictures: (used: string, limit: string | null) => `Gambar aplikasi: ${used} MB${limit ? ` dari ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `ingatan ${used} dari ${budget} MB`,
    lineBudget: (budget: number) => `batas ingatan ${budget} MB`,
    lineCalls: (n: number) => `${n} panggilan`,
    lineErrors: (n: number) => `${n} kesalahan`,
};

export default id;

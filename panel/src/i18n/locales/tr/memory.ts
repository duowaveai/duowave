// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/memory.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/memory';

const tr: PartialTranslation<typeof ru> = {
    pressureNormal: 'Hafıza yeterli',
    pressureWarn: 'Hafıza az',
    pressureCritical: 'Hafıza çok az',
    segSystem: 'Sistem ve Hoparlör',
    segGateway: 'DuoWave',
    segPlugins: 'Uygulamalar',
    segFree: 'Boş',
    title: 'Hoparlör kaynakları',
    segLine: (label: string, mb: number) => `${label} · ${mb} MB`,
    budget: (budget: number, reserve: number) =>
        `Uygulamalara ${budget} MB hafıza ayrıldı. Bir Uygulama yalnızca yükliyken payını kullanır. Boşta olanlar kaldırılır ve hafızayı boşaltır. Sistem ve Hoparlör için ${reserve} MB yedek tutulur.`,
    actionWarn: ' Hafıza çok azaldığında Uygulamalar kapatılmaz, Panel yalnızca uyarır.',
    actionOff: ' Hafıza çok azaldığında, yüklu Uygulamalardan en son açılan kendi kendine kapanır.',
    disk: (free: number, packages: number, reserve: number) =>
        `Depolama: ${free} MB boş, Uygulamalar ${packages} MB kullanıyor, ${reserve} MB ise DuoWave güncellemesi için ayrıldı.`,
    pictures: (used: string, limit: string | null) => `Uygulama görselleri: ${used} MB${limit ? ` / ${limit}` : ''}.`,
    lineMemory: (used: string, budget: number) => `hafıza ${used} / ${budget} MB`,
    lineBudget: (budget: number) => `hafıza bütçesi ${budget} MB`,
    lineCalls: (n: number) => `çağrı ${n}`,
    lineErrors: (n: number) => `hata ${n}`,
};

export default tr;

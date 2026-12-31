// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const tr: PartialTranslation<typeof ru> = {
    backendMetal: "Mac'in GPU'sunda",
    backendVulkan: "GPU'da",
    backendCuda: "NVIDIA GPU'sunda",
    backendRocm: "AMD GPU'sunda",
    backendCpu: 'işlemcide',
    backendThis: 'bu bilgisayarda',
    backendThis__mac: 'bu Mac’te',

    downloading: (done: number, total: number) => `Model indiriliyor · ${done} / ${total} MB`,
    loadingWhile: (serving: string) => `${serving} çalışmaya devam ederken yeni model yükleniyor`,
    loading: 'Model yükleniyor…',
    readyHere: (where: string, device: string, fallback: string) => `burada çalışıyor: ${where}${device}${fallback}`,
    gpuFailed: ', GPU başarısız oldu',
    failedServing: (serving: string) => `${serving} çalışıyor, yenisi başlatılamadı`,
    failed: 'çalışmıyor',
    noModel: 'model seçilmedi',

    titleFailed: 'Dinleme başlatılamadı',
    titleSetup: 'Dinlemeye hazırlanıyor',
    downloadingNote: 'Konuşma tanıma modeli yalnızca bir kez indirilir. Ardından bu bilgisayarda, çevrimdışı çalışır.',
    downloadingNote__mac: 'Konuşma tanıma modeli yalnızca bir kez indirilir. Ardından bu Mac’te, çevrimdışı çalışır.',
    progressLabel: 'Tanıma modeli',
    notStarted: 'Tanıma başlatılamadı.',
    listening: (serving: string) => `Şimdilik ${serving} dinliyor.`,
    retrying: 'Deneniyor…',
    retry: 'Yeniden dene',
};

export default tr;

// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const id: PartialTranslation<typeof ru> = {
    backendMetal: 'GPU Mac',
    backendVulkan: 'GPU',
    backendCuda: 'GPU NVIDIA',
    backendRocm: 'GPU AMD',
    backendCpu: 'CPU',
    backendThis: 'komputer ini',
    backendThis__mac: 'Mac ini',

    downloading: (done: number, total: number) => `mengunduh model · ${done} dari ${total} MB`,
    loadingWhile: (serving: string) => `memuat model baru sementara ${serving} tetap bekerja`,
    loading: 'memuat model…',
    readyHere: (where: string, device: string, fallback: string) => `berjalan di sini, di ${where}${device}${fallback}`,
    gpuFailed: ', GPU gagal',
    failedServing: (serving: string) => `${serving} berjalan, dan yang baru tidak bisa dimulai`,
    failed: 'tidak berjalan',
    noModel: 'belum ada model yang dipilih',

    titleFailed: 'Pendengaran tidak bisa dimulai',
    titleSetup: 'Bersiap mendengarkan',
    downloadingNote: 'Model pengenalan ucapan diunduh satu kali. Setelah itu berjalan di komputer ini, luring.',
    downloadingNote__mac: 'Model pengenalan ucapan diunduh satu kali. Setelah itu berjalan di Mac ini, luring.',
    progressLabel: 'Model pengenalan',
    notStarted: 'Pengenalan tidak bisa dimulai.',
    listening: (serving: string) => `Untuk sementara ${serving} yang mendengarkan.`,
    retrying: 'Mencoba…',
    retry: 'Coba lagi',
};

export default id;

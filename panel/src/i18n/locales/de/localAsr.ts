// German: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const de: PartialTranslation<typeof ru> = {
    backendMetal: 'der GPU des Macs',
    backendVulkan: 'der GPU',
    backendCuda: 'der NVIDIA-GPU',
    backendRocm: 'der AMD-GPU',
    backendCpu: 'der CPU',
    backendThis: 'diesem Computer',
    backendThis__mac: 'diesem Mac',

    downloading: (done: number, total: number) => `Modell wird geladen · ${done} von ${total} MB`,
    loadingWhile: (serving: string) => `ein neues Modell wird geladen, während ${serving} weiterarbeitet`,
    loading: 'Modell wird geladen…',
    readyHere: (where: string, device: string, fallback: string) => `läuft hier, auf ${where}${device}${fallback}`,
    gpuFailed: ', die GPU hat versagt',
    failedServing: (serving: string) => `${serving} läuft, das neue Modell ist nicht gestartet`,
    failed: 'läuft nicht',
    noModel: 'kein Modell ausgewählt',

    titleFailed: 'Zuhören hat nicht gestartet',
    titleSetup: 'Zuhören wird vorbereitet',
    downloadingNote: 'Das Spracherkennungsmodell wird einmal heruntergeladen. Danach läuft es auf diesem Computer, offline.',
    downloadingNote__mac: 'Das Spracherkennungsmodell wird einmal heruntergeladen. Danach läuft es auf diesem Mac, offline.',
    progressLabel: 'Erkennungsmodell',
    notStarted: 'Die Erkennung ist nicht gestartet.',
    listening: (serving: string) => `Vorerst hört ${serving} zu.`,
    retrying: 'Neuer Versuch…',
    retry: 'Erneut versuchen',
};

export default de;

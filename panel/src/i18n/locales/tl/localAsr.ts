// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const tl: PartialTranslation<typeof ru> = {
    backendMetal: 'GPU ng Mac',
    backendVulkan: 'GPU',
    backendCuda: 'NVIDIA GPU',
    backendRocm: 'AMD GPU',
    backendCpu: 'CPU',
    backendThis: 'computer na ito',
    backendThis__mac: 'Mac na ito',

    downloading: (done: number, total: number) => `ina-download ang Model · ${done} sa ${total} MB`,
    loadingWhile: (serving: string) => `naglo-load ng bagong Model habang gumagana pa rin ang ${serving}`,
    loading: 'nilo-load ang Model…',
    readyHere: (where: string, device: string, fallback: string) => `tumatakbo dito, sa ${where}${device}${fallback}`,
    gpuFailed: ', bigo ang GPU',
    failedServing: (serving: string) => `gumagana ang ${serving}, pero hindi umandar ang bago`,
    failed: 'hindi tumatakbo',
    noModel: 'walang napiling Model',

    titleFailed: 'Hindi nagsimula ang pandinig',
    titleSetup: 'Inihahanda na makinig',
    downloadingNote: 'Isang beses lang i-download ang speech recognition Model. Pagkatapos, tumatakbo ito sa computer na ito, offline.',
    downloadingNote__mac: 'Isang beses lang i-download ang speech recognition Model. Pagkatapos, tumatakbo ito sa Mac na ito, offline.',
    progressLabel: 'Recognition Model',
    notStarted: 'Hindi nagsimula ang recognition.',
    listening: (serving: string) => `Makinig muna ang ${serving}.`,
    retrying: 'Sinusubukan…',
    retry: 'Subukan muli',
};

export default tl;

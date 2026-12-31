// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const uk: PartialTranslation<typeof ru> = {
    backendMetal: 'відеокарті Мака',
    backendVulkan: 'відеокарті',
    backendCuda: 'відеокарті NVIDIA',
    backendRocm: 'відеокарті AMD',
    backendCpu: 'процесорі',
    backendThis: 'цьому комп’ютері',
    backendThis__mac: 'цьому Mac',

    downloading: (done: number, total: number) => `завантажую модель · ${done} з ${total} МБ`,
    loadingWhile: (serving: string) => `завантажую нову модель, поки працює ${serving}`,
    loading: 'завантажую модель…',
    readyHere: (where: string, device: string, fallback: string) => `працює тут, на ${where}${device}${fallback}`,
    gpuFailed: ', відеокарта відмовила',
    failedServing: (serving: string) => `працює ${serving}, а нова не запустилася`,
    failed: 'не працює',
    noModel: 'модель не вибрано',

    titleFailed: 'Слух не запустився',
    titleSetup: 'Готую слух',
    downloadingNote: 'Завантажую модель розпізнавання мови один раз. Далі вона працює на цьому комп’ютері, без інтернету.',
    downloadingNote__mac: 'Завантажую модель розпізнавання мови один раз. Далі вона працює на цьому Mac, без інтернету.',
    progressLabel: 'Модель розпізнавання',
    notStarted: 'Розпізнавання не запустилося.',
    listening: (serving: string) => `Поки слухає ${serving}.`,
    retrying: 'Пробую…',
    retry: 'Повторити',
};

export default uk;

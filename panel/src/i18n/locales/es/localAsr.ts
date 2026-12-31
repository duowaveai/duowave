// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const es: PartialTranslation<typeof ru> = {
    backendMetal: 'la GPU del Mac',
    backendVulkan: 'la GPU',
    backendCuda: 'la GPU de NVIDIA',
    backendRocm: 'la GPU de AMD',
    backendCpu: 'el procesador',
    backendThis: 'este equipo',
    backendThis__mac: 'este Mac',

    downloading: (done: number, total: number) => `descargando el modelo · ${done} de ${total} MB`,
    loadingWhile: (serving: string) => `cargando un modelo nuevo mientras ${serving} sigue funcionando`,
    loading: 'cargando el modelo…',
    readyHere: (where: string, device: string, fallback: string) => `funciona aquí, en ${where}${device}${fallback}`,
    gpuFailed: ', la GPU falló',
    failedServing: (serving: string) => `${serving} está funcionando y el nuevo no arrancó`,
    failed: 'no está funcionando',
    noModel: 'ningún modelo seleccionado',

    titleFailed: 'La voz no arrancó',
    titleSetup: 'Preparando la escucha',
    downloadingNote: 'Descarga el modelo de reconocimiento de voz una sola vez. Después funciona en este equipo, sin conexión.',
    downloadingNote__mac: 'Descarga el modelo de reconocimiento de voz una sola vez. Después funciona en este Mac, sin conexión.',
    progressLabel: 'Modelo de reconocimiento',
    notStarted: 'El reconocimiento no arrancó.',
    listening: (serving: string) => `Por ahora escucha ${serving}.`,
    retrying: 'Reintentando…',
    retry: 'Reintentar',
};

export default es;

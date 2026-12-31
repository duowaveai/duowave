// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const pt: PartialTranslation<typeof ru> = {
    backendMetal: 'na GPU do Mac',
    backendVulkan: 'na GPU',
    backendCuda: 'na GPU da NVIDIA',
    backendRocm: 'na GPU da AMD',
    backendCpu: 'no processador',
    backendThis: 'neste computador',
    backendThis__mac: 'neste Mac',

    downloading: (done: number, total: number) => `baixando o modelo · ${done} de ${total} MB`,
    loadingWhile: (serving: string) => `carregando um novo modelo enquanto ${serving} continua funcionando`,
    loading: 'carregando o modelo…',
    readyHere: (where: string, device: string, fallback: string) => `rodando aqui, ${where}${device}${fallback}`,
    gpuFailed: ', a GPU falhou',
    failedServing: (serving: string) => `${serving} está rodando, e o novo não iniciou`,
    failed: 'não está rodando',
    noModel: 'nenhum modelo selecionado',

    titleFailed: 'A escuta não começou',
    titleSetup: 'Preparando para escutar',
    downloadingNote: 'Baixando o modelo de reconhecimento de fala uma única vez. Depois disso, ele roda neste computador, offline.',
    downloadingNote__mac: 'Baixando o modelo de reconhecimento de fala uma única vez. Depois disso, ele roda neste Mac, offline.',
    progressLabel: 'Modelo de reconhecimento',
    notStarted: 'O reconhecimento não começou.',
    listening: (serving: string) => `Por enquanto, ${serving} está escutando.`,
    retrying: 'Tentando…',
    retry: 'Tentar de novo',
};

export default pt;

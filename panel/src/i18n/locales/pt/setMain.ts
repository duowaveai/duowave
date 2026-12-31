// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const pt: PartialTranslation<typeof ru> = {
    attention: 'Vale conferir',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'não funciona',
    notChosen: 'não escolhido',
    limit: 'limite',
    look: 'precisa de atenção',
    preparing: (percent: number | null) => (percent === null ? 'preparando' : `preparando, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Onde a fala é reconhecida',
    whereVoice: 'Onde a voz soa',
    whereModel: 'Onde o modelo pensa',
    whereAbout: 'O dispositivo escolhido funciona enquanto estiver conectado. Quando não está, a casa pega o próximo na ordem.',
    whereHome: 'Como a casa decidir',
    whereHomeSub: 'Pela ordem dos Turbos em “Dispositivos”',
    whereNow: 'Funciona agora',
    whereAway: 'Não conectado',
    // Voice
    // Agent
    // Connections
    nobody: 'Ninguém',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'O DuoWave escolhe os modelos',
    modelPair: (fast: string, smart: string) => `Rápido ${fast}, inteligente ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Nada conectado ainda',
    connectedMore: (names: string, more: number) => `${names} e mais ${more}`,
    // Devices
    // This computer
    launchAtLogin: 'Iniciar no login',
    launchAtLoginSub: 'O DuoWave inicia junto com o computador e funciona em segundo plano.',
    launchAtLoginSub__mac: 'O DuoWave inicia junto com o Mac e funciona em segundo plano.',
    keepAwake: 'Manter o computador acordado',
    keepAwake__mac: 'Manter o Mac acordado',
    keepAwakeSub: 'O agente termina as tarefas enquanto você está fora. A tela pode escurecer.',
};

export default pt;

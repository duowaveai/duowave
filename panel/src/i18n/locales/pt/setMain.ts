// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const pt: PartialTranslation<typeof ru> = {
    attention: 'Vale conferir',
    hearing: 'Audição',
    whereHere: 'aqui',
    whereHelper: 'ajudante',
    whereCloud: 'nuvem',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Voz',
    and: 'e',
    // The state on the right
    works: 'funcionando',
    broken: 'não funciona',
    notChosen: 'não escolhido',
    limit: 'limite',
    look: 'precisa de atenção',
    preparing: (percent: number | null) => (percent === null ? 'preparando' : `preparando, ${percent}%`),
    off: 'desligado',
    starting: 'iniciando',
    downloading: (percent: number | null) => (percent === null ? 'baixando' : `baixando, ${percent}%`),
    stopping: 'parando',
    failed: 'falhou',
    paused: 'espera o “Tentar de novo”',
    notHere: 'não neste computador',
    // Hearing
    hearHere: 'Reconhece a fala neste computador',
    hearHereStation: 'O alto-falante reconhece a fala sozinho',
    hearBy: (name: string) => `“${name}” reconhece a fala`,
    hearCloud: (name: string) => (name ? `A fala é reconhecida na nuvem, ${name}` : 'A fala é reconhecida na nuvem'),
    hearYandex: 'A nuvem do alto-falante reconhece a fala',
    hearNone: 'Ninguém reconhece a fala agora',
    // Model
    whereHearing: 'Onde a fala é reconhecida',
    whereVoice: 'Onde a voz soa',
    whereModel: 'Onde o modelo pensa',
    whereAbout: 'O dispositivo escolhido funciona enquanto estiver conectado. Quando não está, a casa pega o próximo na ordem.',
    whereHome: 'Como a casa decidir',
    whereHomeSub: 'Pela ordem dos Turbos em “Dispositivos”',
    whereNow: 'Funciona agora',
    whereAway: 'Não conectado',
    modelAuto: (provider: string) => `${provider}, o DuoWave escolhe sozinho o modelo rápido e o inteligente`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, rápido ${fast}, inteligente ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Rápido em ${fastProvider}, inteligente em ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Das configurações de inicialização: ${title}, ${model}`,
    modelNone: 'Nenhum modelo escolhido ainda',
    // Voice
    speakHere: 'Responde em voz alta neste computador',
    speakHereStation: 'O alto-falante responde em voz alta sozinho',
    speakBy: (name: string) => `“${name}” responde em voz alta`,
    speakCloud: (name: string) => (name ? `A voz vem da nuvem, ${name}` : 'A voz vem da nuvem'),
    speakAlice: 'Responde com a voz do alto-falante',
    speakNone: 'Ninguém responde em voz alta agora',
    // Agent
    agentBox: 'Na sua própria máquina Linux neste computador',
    agentElsewhere: 'Ainda não há um agente integrado para este computador. Você pode conectar o seu próprio agente na página “Agente”.',
    // Connections
    connectedNone: 'Nada conectado ainda',
    connectedMore: (names: string, more: number) => `${names} e mais ${more}`,
    connectedCount: (n: number) => `${n} conectados`,
    connectedZero: 'nenhum',
    // Devices
    count: (n: number) => (['um', 'dois', 'três', 'quatro'][n - 1] ?? String(n)),
    hears: 'ouve',
    thinks: 'pensa',
    speaks: 'fala',
    thisComputer: 'Este computador',
    offline: (n: number) => `sem conexão: ${n}`,
    // This computer
    launchAtLogin: 'Iniciar no login',
    launchAtLoginSub: 'O DuoWave inicia junto com o computador e funciona em segundo plano.',
    keepAwake: 'Manter o computador acordado',
    keepAwakeSub: 'O agente termina as tarefas enquanto você está fora. A tela pode escurecer.',
};

export default pt;

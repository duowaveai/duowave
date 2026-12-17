// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'passo', other: 'passos' });

const pt: PartialTranslation<typeof ru> = {
    reading: 'Lendo…',
    notHere: 'O controle de tela funciona no app DuoWave em um Mac com Apple silicon.',

    // Model
    modelSection: 'Modelo',
    modelTitle: 'Dexter-1',
    phaseOff: 'Desligado',
    phaseMissing: 'Não baixado',
    phaseInstalling: 'Baixando',
    phaseReady: 'Baixado, dormindo até um comando',
    onDisk: (size: string) => `${size} no disco`,
    phaseStarting: 'Iniciando',
    phaseRunning: 'Em execução',
    sleepTitle: 'O modelo dorme',
    sleepSub: 'Um modelo dormindo devolve cerca de 4,2 GB de memória; o primeiro comando depois do sono espera ele iniciar, até um minuto.',
    sleepNeverSub: 'O modelo nunca dorme e ocupa cerca de 4,2 GB de memória, mas os comandos começam na hora.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Depois de ${minutes} min sem comandos` : `Depois de ${minutes / 60} h sem comandos`),
    sleepNever: 'Nunca',
    phaseFailed: 'Não iniciou',
    download: (size: string) => `Baixar, ${size}`,
    phaseOutdated: 'Saiu uma nova versão',
    update: (size: string) => `Atualizar, ${size}`,
    updateNote: (size: string) => `Saiu uma nova versão do Dexter. O modelo já está no disco: só os programas dele serão baixados, ${size}.`,
    cancel: 'Cancelar',
    retry: 'Tentar de novo',
    stepChecking: 'Verificando o computador',
    stepServer: 'Preparando o ambiente do servidor do Dexter',
    stepClient: 'Preparando o ambiente do cliente do Dexter',
    stepModel: (got: string, total: string) => `Baixando o modelo: ${got} de ${total}`,
    stepVerifying: 'Verificando os arquivos',
    downloadNote: (size: string) =>
        `Só o Dexter-1 e o ambiente dele serão baixados, ${size}. A audição, a voz e o raciocínio são os já escolhidos no DuoWave. Enquanto o modelo trabalha, ocupa cerca de 4,2 GB de memória; sem comandos ele dorme — quando, você escolhe abaixo.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB de memória`,
    machineChip: 'Mac',
    checkAgain: 'Verificar de novo',
    notThisMac: 'Não neste computador: o controle de tela precisa de um Mac com Apple silicon.',
    lowMemory: 'Pouca memória: precisa de 8 GB ou mais.',
    tightOn: 'Ativar mesmo assim',
    tightText: (memory: number) => `Memória no limite, ${memory} GB: o controle de tela vai iniciar, mas outros programas vão sentir.`,
    paused: 'O servidor do Dexter caiu três vezes em cinco minutos e está esperando.',
    remove: 'Remover o modelo',
    removeAsk: 'Remover o modelo Dexter-1?',
    removeText: 'O modelo e o ambiente dele serão removidos. Só um novo download os traz de volta.',

    // Permissions
    permissionsSection: 'Permissões do macOS',
    accessibility: 'Acessibilidade',
    accessibilitySub: 'Clicar e digitar em outros programas.',
    screen: 'Gravação de tela',
    screenSub: 'Ver a tela para saber onde clicar.',
    allowed: 'Permitido',
    allow: 'Permitir',
    permissionHint: 'Se o sistema não perguntou, ative o DuoWave nos Ajustes do Sistema que abriram. A Gravação de tela pode só funcionar depois de reiniciar o DuoWave.',

    // Shared with DuoWave
    sharedSection: 'Compartilhado com o DuoWave',
    thinkingTitle: 'Raciocínio para a tela',
    thinkingNone: 'Nenhum modelo escolhido: escolha um em «Modelo».',
    online: 'pela internet',
    noPictures: 'Este modelo não vê imagens. O controle de tela precisa de um modelo que veja.',
    hearingVoice: 'Audição e a voz das respostas',
    hearingVoiceSub: 'As mesmas de «Voz e audição».',
    open: 'Abrir',

    // How to call it
    callSection: 'Como chamar',
    keyTitle: 'Tecla própria',
    keySub: 'Segure-a e fale: a frase vira na hora um comando para a tela.',
    keyChange: 'Alterar',
    keyTaken: 'Outro programa usa esta tecla: escolha outra.',
    keyUnreadable: 'Isto não parece uma tecla: escolha outra.',
    voiceTitle: 'Por voz',
    voiceSub: 'Comece com «No computador»: «No computador, abra o Lembretes». Ou toque em «Controlar por voz»: cada frase vira um comando até você dizer «chega».',
    listen: 'Controlar por voz',
    listeningTitle: 'Ouvindo comandos',
    listeningSub: 'Cada frase é um comando para a tela. Diga «chega» ou toque no botão para terminar.',
    listenStop: 'Chega',
    listenOnTitle: 'Continuar ouvindo depois de um comando',
    listenOnSub: 'Depois de um comando por voz, o microfone continua ligado. Enquanto a tela trabalha, você pode corrigi-la, perguntar «o que você está fazendo?» ou dizer «depois …». Diga «chega» para terminar.',
    aloudTitle: 'Responder em voz alta',
    aloudSub: 'A tela diz as respostas em voz alta. Desligado, elas aparecem na ilha, e uma notificação avisa quando o trabalho termina.',
    commandTitle: 'Ou escreva',
    commandPlaceholder: 'Por exemplo: abra o Lembretes e crie uma nota «Comprar pão»',
    commandGo: 'Fazer',
    commandTry: 'Testar sem clicar',
    commandTryHint: 'Um passo na tela de verdade: o que o modelo clicaria é marcado nela, nada é clicado',

    // Safety
    safetySection: 'Segurança',
    mayTitle: 'O que é permitido na tela',
    maySub: 'Enviar, comprar ou apagar: só com o seu sim.',
    whoTitle: 'Quem pode chamar por voz',
    whoValue: 'Só você',
    whoStations: 'Você e os alto-falantes da casa',
    whoSub: 'Deste Mac: pela tecla própria, pelo botão e pelas palavras «No computador …». Não pelos alto-falantes.',
    whoStationsSub: 'Deste Mac e pelos alto-falantes da casa: «Alice, no computador …».',
    whoStationsWarn: 'As vozes ainda não são distinguidas: qualquer pessoa perto de um alto-falante poderia dar um comando à tela.',
    phonesTitle: 'Telefones',
    phonesSub: 'Comandos de voz para a tela pelos telefones da casa, em casa e fora dela. Enviar, comprar ou apagar só neste Mac.',

    // A work acts
    actingTitle: 'O DuoWave está controlando a tela',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} feitos` : line),
    actingStarted: 'Iniciando',
    stop: 'Parar',
    escapeHint: 'Escape ou o seu próprio mouse também param.',

    // The rights sheet
    rightAct: 'Clicar e digitar',
    rightActSub: 'Nos apps que não têm uma regra própria abaixo.',
    rightOpen: 'Abrir apps',
    rightDangerous: 'Enviar, comprar, apagar',
    rightDangerousSub: 'Só com o seu «sim» na janela do DuoWave: nunca por voz, nunca na pílula.',
    rightOnline: 'Mostrar a tela a um modelo pela internet',
    rightOnlineSub: 'Quando o raciocínio acontece fora deste Mac, as capturas de tela vão para lá.',
    passwords: 'Senhas e dados de cartão',
    passwordsSub: 'Só você as digita.',
    never: 'Nunca',
    appsTitle: 'Apps',
    appsNone: 'Uma regra aparece aqui depois que você responde «Sempre» à pergunta «Clicar e digitar em …?». A pergunta vem quando «Clicar e digitar» está em «Perguntar».',
    appRemove: 'Remover',
    neverApps: 'DuoWave, Acesso às Chaves e Senhas: nunca, diga o que disser a folha.',
    limitsTitle: 'Limites',
    steps: 'Passos por comando',
    minutes: 'Minutos por comando',

    // The key
    keyWindow: 'A tecla do controle de tela',
    keyRecord: 'Gravar',
    keyPress: 'Pressione a combinação',
    keyCancel: 'Cancelar',
    keyNeedsModifier: 'Precisa de uma combinação com ⌃, ⌥ ou ⌘.',
    keyUnknown: 'Esta tecla não pode ser usada.',
    keyDefault: (label: string) => `Como antes: ${label}`,
    keyHint: 'Segure-a enquanto fala. Solte, e o DuoWave começa.',

    // The switch
    onTitle: 'Controle de tela neste Mac',
    onSub: 'O DuoWave clica e digita na tela ao seu comando. O modelo Dexter-1 roda neste Mac.',
    experimental: 'Recurso experimental',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Passos do comando',
    notesTitle: 'Notas para os apps',
    notesSub: 'Dicas que o DuoWave lê enquanto trabalha em um app.',
    notesHint: 'Cada linha é uma nota, até cinco por app. As notas nunca substituem as perguntas de «O que é permitido na tela».',
    notesNoApps: 'Os apps aparecem aqui quando o DuoWave já tiver trabalhado neles e você tiver respondido «Sempre».',
    notesPlaceholder: 'Por exemplo: responda só em conversas particulares',
    notesSave: 'Salvar',
    notesCancel: 'Cancelar',
    notesDelete: 'Apagar as notas',
    notesWith: 'Com notas',
    notesAdd: 'Adicionar um app',
    notesPick: 'Escolha um app',
    // The layer over the screen: the question in place
};

export default pt;

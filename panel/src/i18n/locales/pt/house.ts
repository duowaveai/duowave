// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const words: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `Bloquear “${name}”?`,
    blockText: 'Ele vai parar de responder até você permitir de novo.',
    blockOk: 'Bloquear',
    addressUnknown: 'endereço desconhecido',
    lastSeen: (address, ago) => `${address} · visto ${ago}`,
    feedNoAnswer: (error) => `O feed não respondeu: ${error}`,
    latestInstalled: 'A versão mais recente está instalada.',
    installTitle: (version) => `Instalar a versão ${version}?`,
    installTextStation: 'O DuoWave vai reiniciar, e o alto-falante vai reconectar sozinho.',
    installTextDevice: 'O DuoWave vai reiniciar, e o painel vai esperar por ele sozinho.',
    installTextFromComputer: 'O computador que roda o alto-falante vai instalar: ele faz uma cópia das configurações, testa a nova versão pela RAM e reinicia o DuoWave. O alto-falante reconecta sozinho.',
    fromComputerStarted: 'O computador está instalando a nova versão no alto-falante — cerca de um minuto.',
    installOk: 'Instalar',
    updates: 'Atualizações',
    version: (version) => `versão ${version}`,
    urgent: 'Atualização urgente',
    urgentText: 'Ela corrige algo importante nesta versão.',
    urgentAuto: 'O DuoWave vai instalá-la sozinho em até uma hora; você também pode fazer isso agora.',
    urgentManual: 'Instale-a o quanto antes.',
    availableVersion: 'Versão disponível: ',
    noFeed: 'Nenhum feed de lançamentos configurado: o DuoWave não procura atualizações.',
    checking: 'Procurando uma nova versão…',
    noNewVersions: (ago: string) => `Nenhuma versão nova, verificado ${ago}`,
    notChecked: 'Ainda não verificado.',
    installing: 'Instalando. O DuoWave vai reiniciar e voltar em alguns segundos.',
    trialTrying: (version, until) =>
        `A versão ${version} está sendo testada na memória do alto-falante até ${until}. Se ela falhar, o alto-falante volta sozinho para a anterior.`,
    trialWaiting: (version) =>
        `A versão ${version} passou no teste e tomou o lugar da anterior: o DuoWave vai reiniciar por alguns segundos quando o alto-falante estiver em silêncio.`,
    trialStuck: (version, why) => `A versão ${version} roda da memória, mas ainda não está no disco: ${why}`,
    trialAppsPaused: 'Os apps do alto-falante estão desligados durante o teste e vão voltar sozinhos.',
    check: 'Verificar',
    installingShort: 'Instalando…',
    updateWindowTitle: (version: string) => `Atualizando para ${version}`,
    updateWindowStarting: 'Começando o download…',
    updateWindowDownloaded: (done: string, total: string) => `Baixados ${done} de ${total} MB`,
    updateWindowDownloadedSoFar: (done: string) => `Baixados ${done} MB`,
    updateWindowInstalling: 'Instalando a nova versão…',
    updateWindowRestarting: 'O DuoWave está reiniciando. O painel volta sozinho.',
    updateWindowKeepOn: 'Mantenha o computador ligado e o DuoWave aberto. Quando tudo estiver pronto, o app reinicia sozinho.',
    updateWindowHide: 'Ocultar',
    updateWindowFailed: 'A atualização não foi instalada',
    updateWindowRetry: 'Tentar de novo',
    updateWindowDone: (version: string) => `Pronto: a versão ${version} está instalada`,
    update: 'Atualizar',
    updateBoth: (version) => `Atualizar o computador e o alto-falante para ${version}`,
    installTextComputerFirst:
        'O computador só dá ao alto-falante a própria versão, e ela é mais antiga. Primeiro o DuoWave neste computador é atualizado — ele reinicia e a janela abre de novo. Depois o computador instala sozinho a nova versão no alto-falante: faz uma cópia das configurações, testa pela RAM e reinicia o DuoWave. Não é preciso apertar mais nada.',
    computerFirstStarted: (version) => `O DuoWave neste computador está sendo atualizado. Quando ele estiver rodando a ${version}, o alto-falante segue sozinho.`,
    followsComputer: (version) => `O alto-falante atualiza para ${version} depois do computador — sozinho, quando o computador estiver rodando a nova versão.`,
    stationAhead: (station, computer) =>
        `O alto-falante roda o DuoWave ${station}, mais novo que o deste computador (${computer}). Atualize o DuoWave no computador.`,
    computerFailed: (error) => `O computador não atualizou o alto-falante: ${error}`,
    installTextOwn: 'O DuoWave neste computador reinicia, e a janela abre de novo.',
    urgentByComputer: 'O computador que roda o alto-falante instala sozinho quando estiver conectado; você também pode fazer isso agora.',
    installAlone: 'Instalar sem o computador',
    installAloneTitle: (version) => `Instalar ${version} sem o computador?`,
    installAloneText:
        'Normalmente o computador que roda o alto-falante o atualiza: faz uma cópia das configurações e instala a própria versão. Sem ele, o alto-falante baixa a nova versão do lançamento, verifica a assinatura e testa pela RAM — se falhar, o alto-falante volta para a anterior. Quando o computador voltar, atualize o DuoWave nele também.',
};

export default words;

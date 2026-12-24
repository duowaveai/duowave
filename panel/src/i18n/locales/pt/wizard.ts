// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const pt: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `Instalar ${name}`,
    lead: 'Vou instalar tudo o que ele precisa e aviso quando você puder chamá-lo.',
    what: 'O que será instalado',
    rights: 'Permitir de uma vez',
    cancel: 'Agora não',
    start: 'Instalar tudo',
    close: 'Fechar',
    hide: 'Ocultar',
    retry: 'Tentar de novo',
    open: 'Abrir',
    later: 'Continue pelo cartão do app — o assistente mostra onde parou.',
    resume: 'Continuar a instalação',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} vai responder em casa`,
    stepVoice: 'A voz no computador',
    stepApp: (name: string) => `${name} está iniciando`,


    sayWord: (word: string) => `Diga: “${word}, como vai?”`,
    sayPhrase: (word: string, phrase: string) => `Diga: “${word}, ${phrase}”`,
    vpnPhrase: 'ligue a VPN',
    readyApp: (name: string) => `Pronto: ${name} está em execução`,
    settling: (name: string) => `${name} ainda está se ajustando`,
    settlingModel: (name: string, percent: number) => `${name} está se ajustando · modelo ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} está se ajustando · voz ${percent} %`,
    settlingStalled: (name: string) => `${name} está se ajustando · o download travou — tentando de novo`,
    settlingAway: (name: string) => `${name} está se ajustando · esperando o computador`,
    settlingFailed: (name: string) => `${name}: a voz não instalou`,
    settlingTitle: (name: string) => `${name} está se ajustando`,
    settlingAbout: 'O personagem e a palavra dele estão no lugar. A voz está instalando no computador — até lá responde a voz antiga, e a nova liga sozinha.',
    settlingModelRow: 'Modelo de voz',
    settlingModelWait: 'preparando o download',
    settlingModelDone: 'instalado',
    settlingAwayLong: 'o computador está offline — continua quando ele voltar',
    settlingVoiceRow: 'Voz do personagem',
    settlingVoiceOn: 'ligando',
    settlingVoiceLater: 'depois do modelo',
    settlingDrop: 'Parar de acompanhar',
    settlingNothingToRetry: 'Nada para tentar de novo: a voz já não espera o modelo.',
    pillWaits: (name: string) => `${name} — esperando o alto-falante`,
    pillPreparing: (name: string) => `${name} — preparando no alto-falante`,
    pillBlocked: (name: string) => `${name}: o alto-falante não consegue baixar o pacote`,
    blockedTitle: (name: string) => `${name} ainda não instala`,
    blockedText: (why: string) => `O alto-falante não consegue baixar o pacote com este personagem. Eu tento de novo a cada dois minutos. O motivo: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'o feed não responde',
    blockedDrop: 'Não instalar',
    blockedKeep: 'Esperar',
    pillGoing: (name: string, percent: number) => `Instalando ${name}, ${percent}%`,
    pillMany: (count: number, percent: number) => `Instalando ${count} ${plural(count, { one: 'app', other: 'apps' })}, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Pronto: ${name}`,
    engineSection: 'Modelo de voz',
    engineOnReady: (engine: string) => `A voz em ${engine} — já está instalada`,
    engineOther: 'Escolher outra',
    engineReady: 'já está no computador',
    engineLoading: (percent: number) => `baixando · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `baixa ${gb} GB · RAM cerca de ${ram} GB`,
    engineWay: { snapshot: 'a voz já está pronta para ele', reference: 'cria a voz a partir de uma amostra', none: '' },
    engineNoRoom: (need: string, free: string) => `não cabe: precisa de ${need} GB, ${free} GB livres`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} GB livres no computador: ${names.join(' e ')} não ${names.length > 1 ? 'cabem' : 'cabe'}. ${fit} ${size ? `cabe — ${size} GB` : 'já está instalado'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `O computador tem ${free} GB livres. O menor modelo, ${smallest}, precisa de ${need} GB. Libere mais ${more} GB.`,
    ramShort: (need: string, free: string) => `RAM no limite: a voz precisa de cerca de ${need} GB, ${free} GB livres — pode travar um pouco.`,
    turboAway: (computer: string) => `O computador “${computer}” está offline — a voz instala quando ele acordar. A escolha fica guardada.`,
    stepModel: (engine: string, computer: string) => `modelo ${engine} em “${computer}”`,
    stepVoiceOn: (name: string, computer: string) => `voz de ${name} em “${computer}”`,
    doneTitle: 'Pronto',
    alice: 'Alto-falante',
};

export default pt;

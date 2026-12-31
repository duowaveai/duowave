// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const pt: PartialTranslation<typeof ru> = {
    pageVoice: 'Voz',
    pageVoiceSub: 'Quem fala, o modelo, a sua voz',
    pageHearing: 'Audição',
    pageHearingSub: 'Quem ouve, o modelo, a palavra',

    waitTitle: 'Uma voz está esperando',
    waitPill: (name: string) => `${name} está esperando a sua decisão`,
    waitPillFailed: (name: string) => `${name}: a voz não iniciou`,
    waitPillModel: (name: string, model: string) => `${name}: instalando ${model}`,
    waitPillAnyModel: (name: string) => `${name}: instalando o modelo de voz`,
    waitPillBackup: (name: string) => `${name}: instalando uma voz reserva`,
    backupCant: (name: string) => `A voz de ${name} não funciona neste computador.`,
    backupCant__mac: (name: string) => `A voz de ${name} não funciona neste Mac.`,
    backupInstall: (name: string, voice: string) => `Instalando a voz reserva ${voice}. Aqui ${name} vai falar com ela.`,
    backupChip: (name: string) => `${name} · voz reserva`,
    waitPillFile: (name: string) => `${name}: baixando a voz`,
    waitPillImprint: (name: string) => `${name}: gravando a voz`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Uma voz está esperando a sua decisão',
    waitOn: (computer: string) => `em “${computer}”`,
    waitMeanwhile: 'Até você responder, a voz anterior continua falando.',
    waitLater: 'Decidir depois',
    waitAdminOnly: 'Só o dono pode responder.',

    modelTitle: (name: string) => `Modelo de voz de “${name}”`,
    modelSub: (computer: string) => `Soa em “${computer}”`,
    modelNow: (engine: string, state: string) => `Agora ${engine}, ${state}`,
    modelApply: (engine: string) => `Mudar para ${engine}`,
    modelApplied: 'A escolha foi salva: o modelo será instalado no computador, e a voz muda sozinha.',
    modelAway: 'O computador com a voz está offline. Você pode escolher o modelo quando ele voltar.',
    modelNone: 'O computador não tem um modelo em que esta voz possa soar, por isso fala a voz reserva.',
    modelNoRoom: (list: string, free: string) => `Estes não cabem no disco: ${list}. ${free} GB livres.`,
    ownHereOnly: 'A voz própria é gravada no computador Turbo. Abra o DuoWave nele: “Configurações” → “Deevi”.',

    ownRowSub: 'Uma voz feita com a sua gravação',
    ownCount: (n: number) => `Vozes gravadas: ${n}`,
    ownCreate: 'Crie a sua voz',

    computerVoices: 'Vozes do computador',
    computerHearing: 'Audição do computador',

    wordTitle: 'Palavra de ativação',
    wordsTitle: 'Palavras',
    wordIs: (word: string) => `Responde a “${word}”.`,
    wordDefault: (word: string) => `Responde a “${word}”, como de fábrica.`,
    wordAbout: 'Uma palavra própria vem com um personagem. Ainda não há palavras, e você pode encontrá-las no catálogo.',
    wordAboutMany: 'Ele ouve uma palavra: ative outra, e a anterior é desativada. Uma palavra desativada não ocupa memória do alto-falante.',
    wordAliceOnly: (word: string) => `Só “${word}”`,
    wordListening: 'Ouvindo',
    wordOff: 'Desativada',
    wordTurnOn: 'Ativar',
    wordTurnOff: 'Desativar',
    wordFind: 'Encontrar uma palavra',
    wordRemoveAll: 'Remover todas as palavras',
    wordRemoveAllTitle: 'Remover todas as palavras?',
    wordRemoveAllText: 'As palavras serão apagadas do alto-falante, liberando a memória e o armazenamento dele. O alto-falante vai responder à própria palavra. Você pode trazer as palavras de volta do catálogo.',
    wordOpen: 'Escolha um personagem',

    briefTitle: 'Voz e audição',
    briefVoice: 'Voz',
    briefHearing: 'Audição',
    briefVoiceAbout: 'Quem fala, o modelo, a sua voz',
    briefHearingAbout: 'O modelo de reconhecimento',

    onbOwnTitle: 'Ou a sua própria voz',
    onbOwnAbout: 'O alto-falante pode responder com a sua voz: leia um minuto de texto em voz alta, e a voz fica pronta em um minuto.',
    onbOwnCreate: 'Crie a sua voz',
    onbOwnOn: 'Pronto: o alto-falante fala com a sua voz.',
    onbOwnStationMissed: (problem: string) => `A voz está pronta, mas o alto-falante não trocou: ${problem}. Troque em “Configurações” → “Deevi”.`,
};

export default pt;

// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'trecho', other: 'trechos' });

const pt: PartialTranslation<typeof ru> = {
    reading: 'Lendo as reuniões',
    notHere: 'As reuniões são gravadas no app DuoWave neste computador.',

    recordSection: 'Gravação',
    start: 'Começar a gravar',
    startSub: 'Seu microfone e o som do computador, ou seja, as outras pessoas na chamada, são gravados. A transcrição sai na hora.',
    startSubMic: 'Seu microfone é gravado. A transcrição sai na hora.',
    stop: 'Parar',
    recording: 'Gravando',
    microphone: (name: string) => `Microfone: ${name}`,
    fellBack: 'O microfone escolhido não está lá, o automático está ouvindo.',
    withSystem: 'O som do computador também é gravado.',
    withoutSystem: 'O som do computador não é gravado, só o microfone.',
    finishing: (left: number) => (left > 0 ? `Terminando a transcrição: falta ${left} ${pieces(left)}.` : 'Salvando a reunião.'),
    waitingWords: 'As palavras aparecem aqui assim que são reconhecidas.',
    missed: (n: number) => `${n} ${pieces(n)} não reconhecidos. O som deles está na gravação.`,
    micStopped: (problem: string) => `O microfone parou de ouvir: ${problem}`,
    systemStopped: (problem: string) => `O som do computador parou de ser gravado: ${problem}`,
    savingFailed: (problem: string) => `A gravação não está sendo salva no disco: ${problem}`,
    you: 'Você',
    others: 'Outros',

    settingsSection: 'Como gravar',
    systemSound: 'Som do computador',
    systemSoundSub: 'As vozes das outras pessoas em Zoom, Meet, Telegram e outras chamadas. Sem ele, só o seu microfone é gravado.',
    systemSoundMac: 'Um Mac grava o próprio som a partir do macOS 14.6. Neste Mac, só o microfone é gravado.',
    systemSoundLinux: 'No Linux, o som do computador ainda não é gravado. Só o microfone é gravado.',
    systemSoundNo: 'Este computador não consegue gravar o próprio som. Só o microfone é gravado.',
    systemSoundAsk: 'Na primeira vez, o macOS pede permissão para gravar o som do computador.',
    languageTitle: 'Idioma da reunião',
    languageSub: 'O idioma em que as pessoas falam. As notas também são escritas nele.',
    hearingTitle: 'Quem reconhece',
    hearingNote: 'O som vai para a nuvem só se a nuvem for a escolhida.',
    micTitle: 'Microfone',

    notesSection: 'Notas',
    templateTitle: 'Tipo de notas',
    templateSub: 'Como o Thinking organiza a reunião: o que foi discutido, o que foi decidido, quem faz o quê.',
    templates: {
        standard_meeting: 'Reunião padrão',
        daily_standup: 'Daily',
        project_sync: 'Sync do projeto',
        retrospective: 'Retrospectiva',
        client_call: 'Chamada com cliente',
    },
    notesAtEnd: 'Notas logo depois da reunião',
    notesAtEndSub: 'Caso contrário, elas são feitas com “Fazer notas” na reunião.',
    writer: (model: string) => `O Thinking escreve as notas: ${model}.`,
    writerAny: 'O Thinking escreve as notas.',
    writerCloud: 'É um modelo na nuvem: a transcrição vai para ele para as notas.',
    writerNone: 'O Thinking escreve as notas, e ele ainda não está configurado.',
    openModel: 'Abrir “Modelo”',

    listSection: 'Reuniões gravadas',
    listEmpty: 'Ainda não há reuniões. Comece a gravar quando uma chamada começar.',
    untitled: (when: string) => `Reunião ${when}`,
    minutes: (n: number) => `${n} min`,
    stateCut: 'Interrompida',
    stateRecording: 'Gravando',
    notesChip: 'Notas',
    writingChip: 'Escrevendo notas',
    kept: 'O som, a transcrição e as notas ficam guardados neste computador, na pasta de dados do DuoWave.',

    back: 'Reuniões',
    notFound: 'Essa reunião não existe.',
    cut: 'A gravação foi interrompida: o app fechou antes de terminar. Tudo até o último ponto de salvamento foi guardado.',
    makeNotes: 'Fazer notas',
    remakeNotes: 'Fazer de novo',
    writingNotes: 'Escrevendo notas…',
    noNotes: 'Ainda não há notas.',
    notesFailed: (problem: string) => `As notas não deram certo: ${problem}`,
    copyNotes: 'Copiar',
    copied: 'Copiado',
    transcript: 'Transcrição',
    transcriptEmpty: 'Não houve palavras na reunião.',
    reveal: (mac: boolean) => (mac ? 'Mostrar no Finder' : 'Mostrar na pasta'),
    remove: 'Excluir reunião',
    removeTitle: 'Excluir a reunião?',
    removeText: 'O som, a transcrição e as notas serão excluídos deste computador. Não será possível recuperá-los.',
    removeYes: 'Excluir',
};

export default pt;

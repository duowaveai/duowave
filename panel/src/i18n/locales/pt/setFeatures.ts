// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Fale, e o texto entra onde está o cursor.',
    meetings: 'Grava a chamada e escreve o que foi combinado.',
    touch: 'Clica e digita na tela conforme você fala.',
    needsAccess: 'Precisa de permissão',
    unfit: 'Não serve para este computador',
    unfit__mac: 'Não serve para este Mac',
    recordings: (n: number): string => (n > 0 ? `Gravações: ${n}` : 'Ainda não há gravações'),

    // What a feature hears with
    auto: 'Automático',
    thisComputer: 'Neste computador',
    thisComputer__mac: 'Neste Mac',
    openPage: (page: string) => `Abrir “${page}”`,

    // Dictation
    moreDictation: 'Idioma, reconhecimento, microfone, sons, entrada de texto',
    hearing: 'Audição',
    sound: 'Som',
    input: 'Entrada de texto',

    // Meeting notes
    moreMeetings: 'Som do computador, idioma, microfone, tipo de notas',
    moreMeetings__mac: 'Som do Mac, idioma, microfone, tipo de notas',
    recent: 'Recentes',
    all: (n: number) => `Todas as ${n}`,
    fewer: 'Mostrar menos',
    transcriptAndNotes: 'Transcrição e notas',

    // ScreenWave
    moreTouch: 'Quem pode chamar, telefones, notas para os apps',
    touchKey: 'Aperte e diga o que fazer.',
    change: 'Alterar',
    choose: 'Escolher',
    works: 'Como funciona',
    touchHearing: 'Audição',
    touchHearingSub: 'Quem ouve os comandos é o mesmo que ouve você na conversa.',
    touchVoice: 'Voz das respostas',
    touchVoiceSub: 'A mesma com que o Deevi responde.',
};

export default words;

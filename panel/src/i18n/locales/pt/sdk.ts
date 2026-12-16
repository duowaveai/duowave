// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const pt: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Teclado',

    // midi.ts
    noBrowserMidi: 'Esta janela não tem MIDI no navegador (o app DuoWave, Safari): o próprio computador escuta o teclado.',
    httpNoMidi: 'O navegador não dá MIDI a uma página no endereço da casa (http): abra o painel no computador com o teclado.',
    exampleKeyboard: 'Exemplo: um teclado na tela. O seu teclado conecta depois do “sim”.',
    gatewayNoKeyboardBrowser: 'O hub não tem teclado. O teclado está neste dispositivo? Conecte-o pelo navegador.',
    gatewayNoKeyboard: 'O hub não tem teclado.',
    plugKeyboardBrowser: 'Conecte o teclado ao computador com o DuoWave (USB). O teclado está neste dispositivo? Conecte-o pelo navegador.',
    plugKeyboard: 'Conecte o teclado ao computador com o DuoWave (USB).',
    midiDenied: 'O navegador não permitiu MIDI: a permissão está nas configurações do site (o ícone do cadeado na barra de endereço).',
    browserNoKeyboard: 'O navegador não vê o teclado: conecte-o a este dispositivo.',
    midiTooBig: 'O arquivo passa de 256 KB — isto não é uma melodia simples.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} não rodou`,
    appOffOnStation: (title: string) => `O app “${title}” está desligado no alto-falante.`,
};

export default pt;

// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['do', 'do♯', 're', 're♯', 'mi', 'fa', 'fa♯', 'sol', 'sol♯', 'la', 'la♯', 'si'];

const es: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Teclado',

    // midi.ts
    noBrowserMidi: 'Esta ventana no tiene MIDI del navegador (la app de DuoWave, Safari): el teclado lo escucha la propia computadora.',
    httpNoMidi: 'El navegador no da MIDI a una página en la dirección del hogar (http): abre el panel en la computadora con el teclado.',
    exampleKeyboard: 'Ejemplo: un teclado en pantalla. Tu propio teclado se conecta después de «sí».',
    gatewayNoKeyboardBrowser: 'El hub no tiene teclado. ¿El teclado está en este dispositivo? Conéctalo a través del navegador.',
    gatewayNoKeyboard: 'El hub no tiene teclado.',
    plugKeyboardBrowser: 'Conecta el teclado a la computadora con DuoWave (USB). ¿El teclado está en este dispositivo? Conéctalo a través del navegador.',
    plugKeyboard: 'Conecta el teclado a la computadora con DuoWave (USB).',
    midiDenied: 'El navegador no permitió MIDI: el permiso está en los ajustes del sitio (el ícono del candado en la barra de direcciones).',
    browserNoKeyboard: 'El navegador no ve un teclado: conéctalo a este dispositivo.',
    midiTooBig: 'El archivo pesa más de 256 KB — no es una melodía simple.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} no se ejecutó`,
    appOffOnStation: (title: string) => `La app «${title}» está apagada en el altavoz.`,
};

export default es;

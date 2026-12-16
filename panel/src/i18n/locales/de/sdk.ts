// German: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'H'];

const words: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Tastatur',

    // midi.ts
    noBrowserMidi: 'Dieses Fenster hat kein Browser-MIDI (die DuoWave-App, Safari): Der Computer selbst hört die Tastatur.',
    httpNoMidi: 'Der Browser gibt einer Seite unter der Heimadresse (http) kein MIDI: Öffnen Sie die Steuerzentrale am Computer mit der Tastatur.',
    exampleKeyboard: 'Beispiel: eine Bildschirmtastatur. Ihre eigene Tastatur wird nach „Ja“ verbunden.',
    gatewayNoKeyboardBrowser: 'Der Hub hat keine Tastatur. Ist die Tastatur an diesem Gerät? Verbinden Sie sie über den Browser.',
    gatewayNoKeyboard: 'Der Hub hat keine Tastatur.',
    plugKeyboardBrowser: 'Schließen Sie die Tastatur an den Computer mit DuoWave an (USB). Ist die Tastatur an diesem Gerät? Verbinden Sie sie über den Browser.',
    plugKeyboard: 'Schließen Sie die Tastatur an den Computer mit DuoWave an (USB).',
    midiDenied: 'Der Browser hat MIDI nicht erlaubt: Die Berechtigung finden Sie in den Website-Einstellungen (das Schloss-Symbol in der Adressleiste).',
    browserNoKeyboard: 'Der Browser sieht keine Tastatur: Schließen Sie sie an dieses Gerät an.',
    midiTooBig: 'Die Datei ist größer als 256 KB – das ist keine einfache Melodie.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} wurde nicht ausgeführt`,
    appOffOnStation: (title: string) => `Die App „${title}“ ist am Lautsprecher ausgeschaltet.`,
};

export default words;

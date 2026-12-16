// French: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['do', 'do♯', 'ré', 'ré♯', 'mi', 'fa', 'fa♯', 'sol', 'sol♯', 'la', 'la♯', 'si'];

const fr: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Clavier',

    // midi.ts
    noBrowserMidi: 'Cette fenêtre n’a pas de MIDI dans le navigateur (l’application DuoWave, Safari) : c’est l’ordinateur lui-même qui entend le clavier.',
    httpNoMidi: 'Le navigateur ne donne pas le MIDI à une page à l’adresse de la maison (http) : ouvrez le tableau de bord sur l’ordinateur avec le clavier.',
    exampleKeyboard: 'Exemple : un clavier à l’écran. Votre propre clavier se connecte après « oui ».',
    gatewayNoKeyboardBrowser: 'Le hub n’a pas de clavier. Le clavier est sur cet appareil ? Connectez-le via le navigateur.',
    gatewayNoKeyboard: 'Le hub n’a pas de clavier.',
    plugKeyboardBrowser: 'Branchez le clavier sur l’ordinateur qui fait tourner DuoWave (USB). Le clavier est sur cet appareil ? Connectez-le via le navigateur.',
    plugKeyboard: 'Branchez le clavier sur l’ordinateur qui fait tourner DuoWave (USB).',
    midiDenied: 'Le navigateur n’a pas autorisé le MIDI : l’autorisation est dans les paramètres du site (l’icône du cadenas dans la barre d’adresse).',
    browserNoKeyboard: 'Le navigateur ne voit pas de clavier : branchez-le sur cet appareil.',
    midiTooBig: 'Le fichier dépasse 256 Ko — ce n’est pas une mélodie simple.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} n’a pas fonctionné`,
    appOffOnStation: (title: string) => `L’application « ${title} » est désactivée sur l’enceinte.`,
};

export default fr;

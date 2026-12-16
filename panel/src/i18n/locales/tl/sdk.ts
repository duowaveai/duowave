// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const tl: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Keyboard',

    // midi.ts
    noBrowserMidi: 'Walang browser MIDI ang window na ito (DuoWave app, Safari): ang computer mismo ang nakakarinig sa keyboard.',
    httpNoMidi: 'Hindibibigyan ng browser ang pahina ng MIDI sa home address (http): buksan ang Panel sa computer na may keyboard.',
    exampleKeyboard: 'Halimbawa: keyboard sa screen. Makakakonekta ang sarili mong keyboard pagkatapos ng “yes”.',
    gatewayNoKeyboardBrowser: 'Walang keyboard ang Hub. Nasa device na ito ang keyboard? Ikonekta ito sa pamamagitan ng browser.',
    gatewayNoKeyboard: 'Walang keyboard ang Hub.',
    plugKeyboardBrowser: 'Isaksak ang keyboard sa computer na may DuoWave (USB). Nasa device na ito ang keyboard? Ikonekta ito sa pamamagitan ng browser.',
    plugKeyboard: 'Isaksak ang keyboard sa computer na may DuoWave (USB).',
    midiDenied: 'Hindi pinayagan ng browser ang MIDI: ang permission ay nasa site settings (ang lock icon sa address bar).',
    browserNoKeyboard: 'Hindi nakikita ng browser ang keyboard: isaksak ito sa device na ito.',
    midiTooBig: 'Lampas 256 KB ang file — hindi ito simpleng melody.',

    // index.tsx
    fnFailed: (fn: string) => `Hindi tumakbo ang ${fn}`,
    appOffOnStation: (title: string) => `Naka-off ang app na “${title}” sa Speaker.`,
};

export default tl;

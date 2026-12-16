// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const hi: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'कीबोर्ड',

    // midi.ts
    noBrowserMidi: 'इस विंडो में ब्राउज़र MIDI नहीं है (DuoWave ऐप, Safari): कीबोर्ड खुद कंप्यूटर सुनता है।',
    httpNoMidi: 'घर के पते (http) पर ब्राउज़र पेज को MIDI नहीं देता: पैनल उस कंप्यूटर पर खोलें जिसमें कीबोर्ड है।',
    exampleKeyboard: 'उदाहरण: स्क्रीन पर बना कीबोर्ड। आपका अपना कीबोर्ड “हाँ” के बाद जुड़ेगा।',
    gatewayNoKeyboardBrowser: 'हब में कीबोर्ड नहीं है। कीबोर्ड इस डिवाइस पर है? इसे ब्राउज़र से जोड़ें।',
    gatewayNoKeyboard: 'हब में कीबोर्ड नहीं है।',
    plugKeyboardBrowser: 'कीबोर्ड को DuoWave वाले कंप्यूटर से जोड़ें (USB)। कीबोर्ड इस डिवाइस पर है? इसे ब्राउज़र से जोड़ें।',
    plugKeyboard: 'कीबोर्ड को DuoWave वाले कंप्यूटर से जोड़ें (USB)।',
    midiDenied: 'ब्राउज़र ने MIDI की इजाज़त नहीं दी: इजाज़त साइट की सेटिंग्स में है (एड्रेस बार में ताले का आइकॉन)।',
    browserNoKeyboard: 'ब्राउज़र कीबोर्ड नहीं देख पा रहा: इसे इस डिवाइस से जोड़ें।',
    midiTooBig: 'फ़ाइल 256 KB से बड़ी है — यह कोई साधारण धुन नहीं है।',

    // index.tsx
    fnFailed: (fn: string) => `${fn} चल नहीं पाया`,
    appOffOnStation: (title: string) => `ऐप “${title}” स्पीकर पर बंद है।`,
};

export default hi;

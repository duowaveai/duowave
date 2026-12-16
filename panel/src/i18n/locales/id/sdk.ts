// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/sdk.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sdk';

const NOTES = ['C', 'C♯', 'D', 'D♯', 'E', 'F', 'F♯', 'G', 'G♯', 'A', 'A♯', 'B'];

const id: PartialTranslation<typeof ru> = {
    // notes.ts: scientific pitch names — C4 is middle C.
    noteShort: (index: number) => NOTES[index],
    noteFull: (index: number, octave: number) => `${NOTES[index]}${octave}`,

    // piano-keys.tsx
    keyboard: 'Papan tombol',

    // midi.ts
    noBrowserMidi: 'Jendela ini tidak punya MIDI browser (aplikasi DuoWave, Safari): komputer sendiri yang mendengarkan papan tombol.',
    httpNoMidi: 'Browser tidak memberi MIDI ke halaman di alamat rumah (http): buka panel di komputer dengan papan tombol.',
    exampleKeyboard: 'Contoh: papan tombol di layar. Papan tombol Anda sendiri tersambung setelah “ya”.',
    gatewayNoKeyboardBrowser: 'Hub tidak punya papan tombol. Apakah papan tombol ada di perangkat ini? Sambungkan lewat browser.',
    gatewayNoKeyboard: 'Hub tidak punya papan tombol.',
    plugKeyboardBrowser: 'Colokkan papan tombol ke komputer yang menjalankan DuoWave (USB). Apakah papan tombol ada di perangkat ini? Sambungkan lewat browser.',
    plugKeyboard: 'Colokkan papan tombol ke komputer yang menjalankan DuoWave (USB).',
    midiDenied: 'Browser tidak mengizinkan MIDI: izinnya ada di pengaturan situs (ikon gembok di bilah alamat).',
    browserNoKeyboard: 'Browser tidak melihat papan tombol: colokkan ke perangkat ini.',
    midiTooBig: 'Berkas melebihi 256 KB — ini bukan melodi sederhana.',

    // index.tsx
    fnFailed: (fn: string) => `${fn} tidak berjalan`,
    appOffOnStation: (title: string) => `Aplikasi “${title}” dimatikan di speaker.`,
};

export default id;

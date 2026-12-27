// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const id: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Periksa',
        stop: 'Berhenti',
        idle: 'Tekan Periksa dan ucapkan beberapa kata.',
        listening: 'Saya mendengar Anda. Ucapkan sesuatu. Bilah ini menunjukkan seberapa jelas Anda terdengar.',
        heard: 'Anda terdengar jelas. Tidak ada yang direkam di mana pun.',
        level: 'Tingkat suara',
        unavailable: 'Mikrofon tidak tersedia di sini.',
        output: 'Speaker',
        outputSystem: 'Sama seperti di sistem',
        listen: 'Dengar',
        chimed: 'Tidak ada bunyi? Pilih speaker lain.',
    },
    hello: {
        listening: 'Mendengarkan…',
        keyOwn: 'Milik sendiri',
        keyPress: 'Tekan tombolnya…',
        atTalk: 'untuk bicara',
        atDictation: 'untuk dikte',
        atTalkHint: 'Tombol ini dipakai untuk bicara',
        atDictationHint: 'Tombol ini dipakai untuk dikte',
        heard: 'Dengar',
        thought: 'Pikir',
        said: 'Ucap',
        pendingHeard: 'Mengenali…',
        pendingThought: 'Berpikir…',
        pendingSaid: 'Mengucapkan jawaban…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} d`,
        allGood: 'Semuanya bekerja. Ucapkan sesuatu yang lain atau lihat contohnya.',
        textOnly: 'Jawaban datang sebagai teks: suaranya belum siap.',
        notReady: 'Selagi ini disiapkan, Anda bisa lanjut.',
    },
    tools: {
        looking: 'Mencari alat di komputer ini…',
        pluginRun: 'Jalankan',
        pluginCancel: 'Jangan sekarang',
        pluginRunning: 'Menjalankan…',
        pluginByHand: 'Jalankan sendiri di terminal:',
        pluginElsewhere: (path: string) => `Claude Code sudah mengenal plugin DuoWave lain, dari folder ${path}. Lepas di terminal dengan claude plugin uninstall duowave@duowave-local dan claude plugin marketplace remove duowave-local, lalu pasang yang ini.`,
        copy: 'Salin',
        copied: 'Disalin',
    },
};

export default id;

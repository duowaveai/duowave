// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const id: PartialTranslation<typeof ru> = {
    keepNone: 'Jangan simpan',
    keepWeek: 'Seminggu',
    keepMonth: 'Sebulan',
    keepYear: 'Setahun',
    keepDays: (days: number) => `${days} hr`,
    noSessions: 'Hub tidak mengembalikan sesi. Coba lagi nanti.',

    stationTitle: 'Speaker',
    disconnected: (ago: string) => `terputus ${ago}`,
    connected: (ago: string) => `tersambung ${ago}`,
    firmware: 'firmware',
    events: 'peristiwa',
    canSpeak: 'bisa bicara',
    yandexOn: 'Cloud speaker tersambung',
    yandexOff: 'Cloud speaker tidak ada',

    noWords: 'Tanpa kata',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` pada ${time}`,
    noSteps: 'Tidak ada langkah: permintaan berakhir sebelum dimulai.',

    keepLabel: 'Simpan jurnal',
    keepAria: 'Berapa lama menyimpan jurnal permintaan',
    deleteAllNow: 'Seluruh jurnal permintaan akan dihapus sekarang.',
    deleteOlderNow: (days: number) => `Permintaan yang lebih lama dari ${days} hr akan dihapus sekarang.`,
    delete: 'Hapus',

    requests: 'Permintaan',
    notKept: 'tidak disimpan',
    keptFor: (days: number) => `disimpan ${days} hr`,
    emptyStation: 'Belum ada apa-apa. Tanyakan pada speaker, dan permintaannya muncul di sini saat ia menjawab.',
    emptyComputer: 'Belum ada apa-apa. Tekan “Ucapkan” dan bertanyalah, dan permintaannya muncul di sini saat DuoWave menjawab.',
    loading: 'Memuat…',
    more: 'Lainnya',

    noRightStation: 'Yang dikatakan ke speaker terlihat oleh siapa pun yang diberi hak jurnal oleh administrator.',
    noRightComputer: 'Yang dikatakan ke DuoWave terlihat oleh siapa pun yang diberi hak jurnal oleh administrator.',
    unsupported: 'Belum didukung',
    unsupportedEmpty: 'Kosong: semua yang diminta sudah ditangani pihak lain.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `dengan kata “${name ?? '…'}”` : activator === 'button' ? 'dengan tombol' : activator === 'answer' ? 'jawaban atas pertanyaan' : 'diketik',
    firstWord: (time: string) => `kata pertama dalam ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `token ${input} → ${output}${cached ? `, ${cached} dari cache` : ''}${rounds > 1 ? `, ${rounds} putaran` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Berpikir',
    thinkingCard: (tokens: string, n: number) => `kartu ${tokens} ${plural(n, { one: 'token', other: 'token' })}`,
    thinkingFast: (step: string) => `jalur cepat: ${step}`,
    thinkingOpened: (groups: string) => `dibuka: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'putaran', other: 'putaran' })}`,
    thinkingFirstWord: (time: string) => `kata pertama ${time}`,
    thinkingShadow: {
        hit: 'kartu di balik layar: cukup',
        miss: 'kartu di balik layar: tidak cukup',
        none: 'kartu di balik layar: tidak perlu alat',
    },
    thinkingWaits: (n: number) => `menunggu: ${n}`,
    thinkingNext: {
        cut: 'dipotong',
        repeated: 'diulang',
        not_that: 'bukan itu',
        answered: 'menjawab pertanyaan',
    },
    thinkingGroups: {
        weather: 'cuaca',
        news: 'berita',
        calendar: 'kalender',
        timers: 'pewaktu',
        alarms: 'alarm',
        memory: 'ingatan',
        works: 'pekerjaan',
        music: 'musik',
        radio: 'radio',
        sound: 'suara',
    },
};

export default id;

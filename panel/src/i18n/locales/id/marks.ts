// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Tandai',
    ready: 'Selesai',
    title: 'Tanda',
    startOn: (title) => `Tandai di “${title}”`,
    empty: 'Tunjuk satu bagian di berkas lalu tulis apa yang harus dilakukan. Tanda terkumpul di sini.',
    none: 'Tidak ada tanda.',
    waiting: 'Belum dikirim',
    sent: 'Terkirim',
    count: (count) => `${count} ${plural(count, { other: 'tanda' })}`,
    inFiles: (count) => `di ${count} ${plural(count, { other: 'berkas' })}`,
    send: 'Kirim',
    sendAll: 'Kirim semua',
    toList: 'Tambah ke daftar',
    drop: (n) => `Hapus tanda ${n}`,
    more: (count) => `${count} lagi`,

    // The place.
    mark: (n, words) => (words ? `Tanda ${n}: ${words}` : `Tanda ${n}`),
    fresh: 'Tanda baru',
    page: (page) => `Halaman ${page}`,
    cell: (cell) => `sel ${cell}`,
    cells: (from, to) => `sel ${from}–${to}`,
    part: 'Sebagian halaman',
    whole: 'Seluruh berkas',
    all: 'Semua',
    answerOf: (n) => `Jawaban untuk pertanyaan ${n}`,
    secondOrWhole: 'Detik ini atau seluruh berkas',
    unpick: 'Batalkan bagian',

    // The line.
    show: {
        picture: 'Ketuk bagian foto',
        first: 'Ketuk bagian halaman',
        pdf: 'Ketuk bagian halaman',
        page: 'Ketuk bagian halaman',
        text: 'Pilih kata atau paragraf',
        markdown: 'Pilih kata atau paragraf',
        document: 'Pilih kata atau paragraf',
        message: 'Pilih kata atau paragraf',
        table: 'Ketuk sebuah sel',
        film: 'Ketuk gambar atau tulis',
        sound: 'Geser di jalur waktu',
    },
    here: 'Apa yang diubah di sini?',
    toWhole: 'Apa yang dilakukan pada seluruh berkas?',
    change: 'Ubah tanda',
    answer: 'Jawaban Anda',
    noRoom: {
        many: 'Paling banyak 50 tanda sekali kirim. Kirim yang ini lalu mulai daftar baru.',
        long: 'Terlalu panjang untuk satu tanda, paling banyak 1000 karakter.',
        all: 'Teks di tanda sudah terlalu banyak. Kirim yang ini lalu mulai daftar baru.',
    },

    // The track of a film or a sound.
    play: 'Putar',
    pause: 'Jeda',
    track: 'Waktu',

    // The task that makes them.
    doing: 'Mengerjakan perubahan',

    // What became of it.
    states: { wait: 'Menunggu', done: 'Selesai', asks: 'Perlu jawaban', left: 'Belum dikerjakan', said: 'Dijawab di chat' },
    was: 'Sebelum',
    became: 'Sesudah',
    compare: 'Bandingkan versi',
};

export default words;

// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const id: PartialTranslation<typeof ru> = {
    title: 'Tanya AI',
    aboutStation: 'Model dan alat yang sama dengan speaker, hanya tanpa speaker itu sendiri.',
    aboutComputer: 'Obrolan yang sama seperti dengan suara, hanya dalam bentuk teks dan dengan semua server yang terhubung.',
    metaModel: 'model',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · alat MCP: ${tools}`,
    unreachable: 'DuoWave tidak menjawab. Coba lagi.',
    questionLabel: 'Pertanyaan',
    placeholder: 'Contoh: apa yang kita punya hari ini di Todoist?',
    ask: 'Tanya',
    restart: 'Mulai ulang',
    introStation:
        'Tanyakan apa yang akan Anda tanyakan ke speaker: model menjawab dengan kata-kata dan, jika perlu, memanggil alat dari server yang terhubung. Perintah untuk speaker itu sendiri tidak dijalankan di sini.',
    introComputer:
        'Tanyakan apa yang akan Anda tanyakan dengan suara: model menjawab dengan kata-kata dan, jika perlu, memanggil alat dari server yang terhubung. Ini obrolan yang sama seperti tombol “Ucapkan”.',
    firstWord: (seconds: string) => `Kata pertama dalam ${seconds} dtk`,
    outsideText: 'teks dari internet',
    waitingServer: 'Menunggu server',

    sheet: {
        allow: 'Izinkan',
        decline: 'Tolak',
        open: 'Buka',
        keep: 'Simpan ke Dokumen',
        details: 'Detail',
        fewer: 'Sembunyikan detail',
        always: 'Selalu diizinkan',
        alwaysNote: 'Langkah seperti ini tidak akan ditanyakan lagi.',
        savedHere: 'Disimpan di komputer ini',
        savedHere__mac: 'Disimpan di Mac ini',
        allowed: 'Diizinkan',
        declined: 'Ditolak',
        failed: 'Gagal',
        noAnswer: 'Tidak ada jawaban',
        later: 'Nanti saja',
        putOff: 'Ditunda',
        unfold: (head: string) => `Buka: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Ini bisa diizinkan di rumah, di jendela DuoWave.',
        tapOnly: 'Hanya dengan ketukan',
        working: 'Mengirim jawaban…',
    },
};

export default id;

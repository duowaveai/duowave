// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const id: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'laptop',
        weak: 'lemah untuk model di atasnya sendiri',
    },
    speaker: {
        alice: 'Alisa',
        callNote: 'Setiap kata di speaker memakai 8–14 MB RAM.',
    },
    mind: {
        why: {
            parakeet: 'memahami 25 bahasa Eropa dan berjalan cepat di komputer ini',
            parakeet__mac: 'memahami 25 bahasa Eropa dan berjalan cepat di Mac ini',
            whisperTurbo: 'memahami hampir semua bahasa dan berjalan baik di komputer ini',
            whisperTurbo__mac: 'memahami hampir semua bahasa dan berjalan baik di Mac ini',
            gigaam: 'paling pintar memahami bahasa Rusia dan hemat RAM',
            whisperSmall: 'ringan: tidak membebani komputer lemah',
            whisperSmall__mac: 'ringan: tidak membebani Mac lemah',
            piper: 'terdengar alami dan berjalan di prosesor',
            alba: 'bahasa ini belum punya suaranya sendiri, yang bicara suara bahasa Inggris',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} dari ${total} MB`,
    },
    more: {
        phoneTitle: 'Ponsel',
        phoneLead: 'Panel dan percakapan dari ponsel. Arahkan kamera ke kode.',
        phoneQr: 'Tampilkan kode',
        phoneNext: 'Kode untuk ponsel',
        speakerTitle: 'Speaker',
        speakerLead: 'Yandex Station mendengar dan menjawab di ruangan.',
        speakerMac: 'Mac akan meminta akses jaringan lokal: begitulah DuoWave menemukan speaker.',
        speakerRoot: 'Speaker harus punya root dan SSH.',
        speakerGuide: 'Cara mendapatkan root',
        speakerOpen: 'Cari speaker',
        speakerNext: 'Mencari speaker',
        speakerDone: 'Terhubung',
        turboLead: 'Mini-PC, Mac mini, atau komputer lain mengambil pekerjaan berat: suara, model, dan agen.',
        turboOpen: 'Tambah Turbo',
        turboWait: 'Kode 6 digitnya akan muncul di sini. Menunggu komputer meminta.',
        turboJoined: (name: string) => (name ? `“${name}” terhubung` : 'Turbo terhubung'),
        turboNext: 'Komputer kedua',
        wordDownloads: (size: string) => `Mengunduh ${size}`,
        deviceTitle: 'Perangkat DuoWave',
        deviceLead: 'Gantungan kunci bulat dengan layar: di sanalah Deevi tinggal, mendengar dan menjawab. Juga jam tangan, earphone, dan apa pun yang punya mikrofon.',
        soon: 'Segera',
        again: 'Buka',
        done: 'Selesai',
    },
    done: {
        dictationOff: 'nonaktif',
        notChosen: 'belum dipilih',
    },
};

export default id;

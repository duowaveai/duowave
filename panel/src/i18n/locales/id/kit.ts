// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Satu' : n} ${plural(n, { one: 'pekerjaan', other: 'pekerjaan' })}`;

const id: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} menunggu Anda`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'satu' : running) : things(running)} berjalan`);
        return parts.length ? `${name}. ${parts.join(', ')}. Pengaturan cepat` : `${name}. Pengaturan cepat`;
    },
    waitingWord: (n: number) => (n === 1 ? 'menunggu Anda' : 'menunggu Anda'),
    runningWords: (n: number) => `${n} berjalan`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Lainnya',
    foldChanged: (n: number) => `Diubah: ${n}`,
    backTo: (label: string) => `Kembali: ${label}`,
    close: 'Tutup',
    more: 'Lainnya',
    page: {
        title: 'Kit',
        lead: 'Setiap bagian digambar dari papan kanvas “Satu antarmuka DuoWave”. Bandingkan dengan itu.',
        buttons: 'Tombol',
        dark: 'Simpan',
        plain: 'Batal',
        outline: 'Sesuaikan',
        danger: 'Putuskan',
        busy: 'Menyimpan',
        switches: 'Sakelar dan pilihan',
        rows: 'Baris',
        rowTitle: 'Pendengaran',
        rowSub: 'Mengenali ucapan di komputer ini',
        rowSub__mac: 'Mengenali ucapan di Mac ini',
        works: 'berfungsi',
        toggleTitle: 'Jaga komputer tetap terjaga',
        toggleSub: 'Agen menyelesaikan pekerjaannya saat Anda tidak ada. Layar boleh mati.',
        fields: 'Kolom',
        fieldLabel: 'Tanda tangan pesan',
        search: 'Cari koneksi',
        cards: 'Kartu',
        cardTitle: 'Berita tentang Linux 6.18',
        cardSub: 'Agen membaca sumber: 4 dari 6',
        stop: 'Berhenti',
        progress: 'Sumber dibaca',
        board: 'Papan proyek',
        boardPlan: [
            { text: 'Cari penerbangan langsung pagi', state: 'done' as const },
            { text: 'Hotel tenang di tepi laut', state: 'working' as const },
            { text: 'Meja untuk malam pertama', state: 'pending' as const },
            { text: 'Pesan dan bayar', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Lena',
        windows: 'Jendela',
        openWindow: 'Buka jendela',
        openConfirm: 'Tanya',
        windowTitle: 'Telegram',
        windowAbout: 'terhubung',
        innerTitle: 'Ke mana menulis',
        innerOpen: 'Buka jendela dari jendela',
        confirmTitle: 'Putuskan Telegram?',
        confirmText: 'DuoWave akan berhenti menulis kepada Anda dan mengambil tugas dari sana. Anda bisa menghubungkannya lagi kapan saja.',
        chips: ['Biasa', 'Lebih singkat', 'Lebih rinci', 'Dengan lelucon', 'Lebih tegas'],
        segments: ['Layar utama', 'Daftar', 'Katalog'],
        filters: ['Semua', 'Di layar utama', 'Dibuat oleh Anda'],
        chip: 'widget',
    },
};

export default id;

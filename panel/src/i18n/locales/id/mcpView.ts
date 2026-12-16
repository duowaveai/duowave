// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const id: PartialTranslation<typeof ru> = {
    closed: 'Jendela ditutup',
    stopped: 'Jendela menulis terlalu sering, jadi dihentikan.',
    failed: (why: string) => `Jendela tidak dapat dibuka. ${why}`,
    fullscreen: 'Layar penuh',
    inline: 'Keluar dari layar penuh',
    close: 'Tutup jendela',
    frameTitle: (tool: string, server: string) => `Jendela “${tool}”, server “${server}”`,
    asked: (list: string) => `Jendela membutuhkan alamat lagi: ${list}. Anda dapat mengizinkannya di “Koneksi”.`,
    callTitle: 'Jendela meminta untuk menjalankan alat',
    callOk: 'Jalankan',
    messageTitle: 'Jendela ingin menulis ke obrolan',
    messageOk: 'Kirim',
    linkTitle: 'Buka tautan?',
    linkText: (server: string, url: string) => `Jendela “${server}” membuka ${url}`,
    linkOk: 'Buka',
    declined: 'Orangnya tidak menyetujui.',
    appFrameTitle: (title: string) => `Jendela “${title}”`,
    appFailed: (why: string) => `Jendela tidak dapat dibuka: ${why}`,
    appNoResources: 'Jendela aplikasi tidak membaca resource. Ambil data dengan fungsi aplikasi.',
    appFileTooBig: 'Gambar terlalu besar untuk jendela.',
};

export default id;

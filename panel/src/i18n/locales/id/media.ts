// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const id: PartialTranslation<typeof ru> = {
    viewerLabel: 'Pratinjau',
    close: 'Tutup',
    previous: 'Kembali',
    next: 'Berikutnya',
    counter: (n: number, of: number) => `${n} dari ${of}`,
    fullscreen: 'Layar penuh',
    share: 'Bagikan',
    original: 'Unduh yang asli',
    opening: 'Membuka…',
    notShown: 'Browser tidak menampilkan berkas ini, tetapi Anda bisa mengunduhnya.',
    notPlayed: 'Browser tidak memutar berkas ini, tetapi Anda bisa mengunduhnya.',
    failed: 'gagal membuka',
    noViewer: 'pratinjau panel tidak ada di sini',
    nothing: 'tidak ada yang ditampilkan',
    ownPath: 'perlu jalur ke berkas di foldernya sendiri, misalnya episodes/01.mp4',
    draftNoFolder: 'draf tidak punya foldernya sendiri',
    model3d: 'Model 3D',
    model3dHint: 'Putar dengan jari atau tetikus, perbesar dengan dua jari atau roda',
    model3dLoading: 'Memuat model…',
    model3dFailed: 'Model tidak bisa dibuka',
    model3dTooBig: 'Model lebih dari 20 MB: tidak bisa diputar di sini',
    model3dNoGl: '3D tidak bisa digambar di sini',
    model3dFile: 'Ini berkas untuk mencetak atau program 3D lain: Anda bisa mengunduhnya.',
};

export default id;

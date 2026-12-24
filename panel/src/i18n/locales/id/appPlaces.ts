// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'Lainnya',
    moreCount: (n: number) => `${n} lainnya`,
    moreApps: 'Aplikasi lainnya',
    fold: 'Tampilkan lebih sedikit',
    pageComes: 'Aplikasi sedang dimuat',
    pageAway: 'Hub tidak menjawab. Halaman akan terbuka saat hub kembali.',
    title: 'Aplikasi di menu',
    setup: 'Yang ditampilkan di kiri dan di bawah',
    tune: 'Sesuaikan',
    side: 'Di kiri',
    dock: 'Di bawah',
    inSide: (app: string) => `${app}, di kiri`,
    inDock: (app: string) => `${app}, di bawah`,
    drag: 'Seret untuk mengubah urutan',
    move: (app: string) => `${app}: pindahkan dengan panah atas dan bawah`,
    moved: (app: string, at: number, of: number) => `${app}: posisi ${at} dari ${of}`,
    under: 'di “Lainnya”',
    sideNote: 'Jika ada lebih dari enam aplikasi, lima yang pertama terlihat dan sisanya bisa dibuka.',
    dockNote: (n: number) => `Di bagian bawah layar ini muat ${n} aplikasi. Jika Anda memilih lebih banyak, tombol terakhir menjadi “Lainnya”.`,
    dockEverywhere: 'Di komputer muat empat aplikasi, di ponsel dua. Sisanya masuk ke “Lainnya”.',
    appsCome: 'Aplikasi sedang dimuat',
    away: 'Hub tidak menjawab. Menu bisa diatur saat hub kembali.',
    none: 'Aplikasi yang punya halaman sendiri muncul di sini.',
    newApps: 'Aplikasi baru',
    after: 'Setelah dipasang, taruh aplikasi',
    afterAbout: 'Hanya aplikasi yang punya halaman sendiri',
    afterAsks: 'Sesuai permintaan aplikasi',
    afterSide: 'Di kiri',
    afterNone: 'Tidak di mana pun',
    where: 'Di mana ditampilkan',
    whereSide: 'Di daftar sebelah kiri',
    whereDock: 'Di bawah',
    whole: 'Semua aplikasi di menu',
    news: (n: number) => `${n} baru`,
    hasNews: 'Ada yang baru',
    showNews: 'Tampilkan angka',
    showNewsAbout: 'Berapa banyak yang baru di aplikasi',
    newsOf: (app: string) => `${app}, jumlah yang baru`,
};

export default words;

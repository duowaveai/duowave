// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const id: PartialTranslation<typeof ru> = {
    title: 'Sekarang',
    view: 'Cara menampilkan',
    desk: 'Layar utama',
    list: 'Daftar',
    loading: 'Membaca apa yang sedang terjadi…',
    unavailable: 'Umpan «Sekarang» gagal dimuat.',
    nothing: 'Tidak ada yang sedang terjadi dan tidak ada yang menunggu Anda.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} pekerjaan menunggu Anda, ${going} sedang berjalan.`
            : going > 0
              ? `${going} pekerjaan sedang berjalan.`
              : 'Sekarang tidak ada yang terjadi.',
    all: 'Seluruh daftar',
    hintsLead: 'Katakan, misalnya:',
    toolsHint: 'Hubungkan alat AI Anda dan pekerjaan mereka akan muncul di sini. Itu ada di «Aplikasi», di tab «Koneksi».',
    toolsOpen: 'Hubungkan',
};

export default id;

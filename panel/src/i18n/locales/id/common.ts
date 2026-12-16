// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const id: PartialTranslation<typeof ru> = {
    save: 'Simpan',
    cancel: 'Batal',
    close: 'Tutup',
    delete: 'Hapus',
    remove: 'Hapus',
    add: 'Tambah',
    edit: 'Edit',
    retry: 'Coba lagi',
    back: 'Kembali',
    next: 'Lanjut',
    done: 'Selesai',
    yes: 'Ya',
    no: 'Tidak',
    ok: 'OK',
    on: 'Aktif',
    off: 'Nonaktif',
    enable: 'Nyalakan',
    disable: 'Matikan',
    loading: 'Memuat…',
    wait: 'Sebentar…',
    saved: 'Disimpan',
    error: 'Kesalahan',
    errorCode: (status: number) => `Kesalahan ${status}`,
    gatewayUnavailable: 'Hub tidak dapat dijangkau — silakan coba lagi.',
    notFromGateway: 'File bukan dari hub',
    stationAnswersAgain: 'Speaker menjawab lagi — silakan coba lagi.',
    more: 'Lainnya',
    show: 'Tampilkan',
    hide: 'Sembunyikan',
    open: 'Buka',
    copy: 'Salin',
    copied: 'Disalin',
    search: 'Cari',
    nothingFound: 'Tidak ada hasil',
    language: 'Bahasa',
    minutes: (n: number) => `${n} ${plural(n, { other: 'menit' })}`,
    seconds: (n: number) => `${n} ${plural(n, { other: 'detik' })}`,
    hours: (n: number) => `${n} ${plural(n, { other: 'jam' })}`,
    days: (n: number) => `${n} ${plural(n, { other: 'hari' })}`,
};

export default id;

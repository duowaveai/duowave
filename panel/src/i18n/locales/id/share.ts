// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const id: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'tautan aplikasi diizinkan oleh pemilik',
    cannotAsk: 'panel tidak bisa bertanya',
    badSender: 'from: person atau app/<id>',
    cannotShare: 'panel tidak bisa menampilkan “Bagikan”',
    fileNotHouse: 'file harus berupa alamat di folder rumah: files/…',
    nothingToSend: 'tidak ada yang dikirim: butuh address atau text',
    cannotRecord: 'panel tidak bisa merekam',
    folderNotHouse: 'folder harus berupa alamat di folder rumah: files/…',
    recordCancelled: 'rekaman dibatalkan',
    recordBusy: 'rekaman sudah berjalan',
    draftNoShare: 'draf tidak mengirim',
    draftNoFolder: 'draf tidak punya folder sendiri',
    draftSettings: 'pengaturan draf diubah di bengkel',
    settingsAdminOnly: 'pengaturan aplikasi diubah oleh pemilik',
    title: 'Bagikan',
    textOnly: 'teks',
    fileNotReady: (why: string) => `File belum siap: ${why}`,
    menuFailed: (why: string) => `Menu tidak terbuka: ${why}`,
    savedToVideos: (name: string) => `Disimpan ke “Video”: ${name}`,
    downloaded: 'Diunduh',
    textCopied: 'Teks disalin',
    copyRefused: 'Browser tidak mengizinkan menyalin. Pilih teksnya dan salin sendiri.',
    pageOpened: (title: string, fromApp: boolean) =>
        `Halaman “${title}” terbuka di tab baru: pilih filenya di sana ${fromApp ? 'dari “Video” atau unduhan' : 'dari folder Anda'}.`,
    sent: (title: string) => `Terkirim: ${title}`,
    done: 'Selesai',
    sendMenu: 'Kirim…',
    saveToVideos: 'Simpan ke “Video”',
    download: 'Unduh',
    copyText: 'Salin teks',
    sending: 'Mengirim…',
    gatewaySendsTitle: 'DuoWave mengirim',
    pagesTitle: 'Platform, unggah filenya sendiri',
    send: 'Kirim',
    openPage: 'Buka',
    recordTitle: 'Rekam dengan suara Anda sendiri',
    upTo: (seconds: number) => `hingga ${seconds} dtk`,
    saving: 'Menyimpan…',
    record: 'Rekam',
    stop: (seconds: number) => `Berhenti · ${seconds} dtk`,
    cancel: 'Batal',
    micToApp: 'Mikrofon dibuka oleh panel, jendela aplikasi tidak pernah menerimanya. Rekaman masuk ke folder aplikasi.',
    intoFolder: (name: string) => `Rekaman masuk ke “${name}”.`,
    asks: (title: string) => `“${title}” meminta`,
    once: 'Jawab sekali, setelah itu tidak ada pertanyaan lagi. Anda bisa mengubahnya di “Tautan” aplikasi.',
    allowAll: 'Izinkan semua',
    notNow: 'Nanti saja',
    leavesHouseShort: 'keluar dari rumah',
};

export default id;

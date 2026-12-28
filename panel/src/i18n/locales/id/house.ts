// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const id: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `Blokir “${name}”?`,
    blockText: 'Ia tidak akan menjawab sampai Anda mengizinkannya lagi.',
    blockOk: 'Blokir',
    addressUnknown: 'alamat tidak diketahui',
    lastSeen: (address, ago) => `${address} · terlihat ${ago}`,
    feedNoAnswer: (error) => `Feed tidak menjawab: ${error}`,
    latestInstalled: 'Versi terbaru sudah terpasang.',
    installTitle: (version) => `Pasang versi ${version}?`,
    installTextStation: 'DuoWave akan dimulai ulang, dan speaker akan terhubung kembali sendiri.',
    installTextDevice: 'DuoWave akan dimulai ulang, dan panel akan menunggunya sendiri.',
    installTextFromComputer: 'Komputer yang menjalankan speaker akan memasangnya: ia menyalin pengaturan, mencoba versi baru dari RAM dan memulai ulang DuoWave. Speaker terhubung kembali sendiri.',
    fromComputerStarted: 'Komputer sedang memasang versi baru di speaker — sekitar satu menit.',
    installOk: 'Pasang',
    updates: 'Pembaruan',
    version: (version) => `versi ${version}`,
    urgent: 'Pembaruan mendesak',
    urgentText: 'Ia memperbaiki sesuatu yang penting di versi ini.',
    urgentAuto: 'DuoWave akan memasangnya sendiri dalam satu jam; Anda juga bisa melakukannya sekarang.',
    urgentManual: 'Pasang sesegera mungkin.',
    availableVersion: 'Versi tersedia: ',
    noFeed: 'Feed rilis belum diatur: DuoWave tidak memeriksa pembaruan.',
    checking: 'Memeriksa versi baru…',
    noNewVersions: (ago: string) => `Tidak ada versi baru, diperiksa ${ago}`,
    notChecked: 'Belum diperiksa.',
    installing: 'Memasang. DuoWave akan dimulai ulang dan kembali dalam beberapa detik.',
    trialTrying: (version, until) =>
        `Versi ${version} sedang dicoba dari memori speaker sampai ${until}. Jika gagal, speaker kembali sendiri ke versi sebelumnya.`,
    trialWaiting: (version) =>
        `Versi ${version} lolos uji coba dan menggantikan versi sebelumnya: DuoWave akan dimulai ulang beberapa detik saat speaker sedang diam.`,
    trialStuck: (version, why) => `Versi ${version} berjalan dari memori tapi belum ada di disk: ${why}`,
    trialAppsPaused: 'Aplikasi speaker dimatikan selama uji coba dan akan menyala kembali sendiri.',
    check: 'Periksa',
    installingShort: 'Memasang…',
    updateWindowTitle: (version: string) => `Memperbarui ke ${version}`,
    updateWindowStarting: 'Memulai unduhan…',
    updateWindowDownloaded: (done: string, total: string) => `Terunduh ${done} dari ${total} MB`,
    updateWindowDownloadedSoFar: (done: string) => `Terunduh ${done} MB`,
    updateWindowInstalling: 'Memasang versi baru…',
    updateWindowRestarting: 'DuoWave dimulai ulang. Panel akan kembali sendiri.',
    updateWindowKeepOn: 'Biarkan komputer tetap menyala dan DuoWave terbuka. Saat semuanya siap, aplikasi dimulai ulang sendiri.',
    updateWindowHide: 'Sembunyikan',
    updateWindowFailed: 'Pembaruan tidak terpasang',
    updateWindowRetry: 'Coba lagi',
    updateWindowDone: (version: string) => `Selesai: versi ${version} terpasang`,
    update: 'Perbarui',
    updateBoth: (version) => `Perbarui komputer dan speaker ke ${version}`,
    installTextComputerFirst:
        'Komputer hanya memberi speaker versinya sendiri, dan itu lebih lama. Pertama DuoWave di komputer ini diperbarui — ia dimulai ulang dan jendela terbuka lagi. Lalu komputer memasang versi baru di speaker sendiri: menyalin pengaturan, mencobanya dari RAM dan memulai ulang DuoWave. Tidak ada yang perlu ditekan lagi.',
    computerFirstStarted: (version) => `DuoWave di komputer ini sedang diperbarui. Setelah menjalankan ${version}, speaker mengikuti sendiri.`,
    followsComputer: (version) => `Speaker diperbarui ke ${version} setelah komputer — sendiri, saat komputer menjalankan versi baru.`,
    stationAhead: (station, computer) =>
        `Speaker menjalankan DuoWave ${station}, lebih baru daripada komputer ini (${computer}). Perbarui DuoWave di komputer.`,
    computerFailed: (error) => `Komputer tidak memperbarui speaker: ${error}`,
    installTextOwn: 'DuoWave di komputer ini dimulai ulang, dan jendela terbuka lagi.',
    urgentByComputer: 'Komputer yang menjalankan speaker memasangnya sendiri saat daring; Anda juga bisa melakukannya sekarang.',
    installAlone: 'Pasang tanpa komputer',
    installAloneTitle: (version) => `Pasang ${version} tanpa komputer?`,
    installAloneText:
        'Biasanya komputer yang menjalankan speaker memperbaruinya: ia menyalin pengaturan dan memasang versinya sendiri. Tanpa komputer, speaker mengunduh versi baru dari rilis sendiri, memeriksa tanda tangannya dan mencobanya dari RAM — jika gagal, speaker kembali ke versi sebelumnya. Setelah komputer kembali, perbarui juga DuoWave di sana.',
};

export default id;

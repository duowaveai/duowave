// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const id: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Izinkan dua hal untuk DuoWave',
    stepAboutMac:
        'macOS bertanya dulu sebelum program bisa mendengar Anda atau menemukan perangkat di jaringan rumah Anda. Tekan “Izinkan” di sini, lalu di jendela macOS.',
    stepTitleWindows: 'Windows memblokir sesuatu',
    stepAboutWindows: 'Tanpa ini, DuoWave tidak bisa menemukan speaker atau tidak bisa mendengar Anda. Setiap baris punya tombol untuk memperbaikinya.',
    later: 'Nanti',
    allDone: 'Semuanya diizinkan. Lanjut.',

    localNetwork: 'Jaringan lokal',
    localNetworkWhy: 'Untuk menemukan speaker dan komputer lain di rumah.',
    microphone: 'Mikrofon',
    microphoneWhy: 'Untuk mendengar Anda saat Anda menekan “Bicara” atau tombol bicara.',
    microphoneWhyWindows: 'Windows mematikan mikrofon untuk program, jadi DuoWave tidak bisa mendengar Anda.',
    notifications: 'Notifikasi',
    notificationsWhy: 'Untuk memberi tahu Anda saat tugas selesai atau Deevi butuh jawaban Anda.',
    accessibility: 'Aksesibilitas',
    accessibilityWhy: 'Untuk memasukkan teks dikte ke program apa pun.',
    screenRecording: 'Rekaman layar',
    screenRecordingWhy: 'Untuk mengendalikan layar dengan suara: DuoWave melihat ke mana harus mengeklik.',
    firewall: 'Firewall',
    firewallWhy: 'Windows Firewall menghalangi perangkat lain menghubungi komputer ini: speaker, ponsel, komputer kedua.',
    firewallWhyLinux: 'Firewall (ufw atau firewalld) menghalangi speaker, ponsel, dan hub menghubungi komputer ini dan membuatnya tidak bisa ditemukan.',
    networkProfile: 'Jaringan publik',
    networkProfileWhy: (names: string) =>
        `Windows menandai jaringan “${names}” sebagai publik. Di jaringan seperti itu, Windows tidak membiarkan siapa pun menghubungi komputer.`,

    granted: 'Diizinkan',
    waiting: 'Menunggu jawaban Anda',
    ask: 'Izinkan',
    open: 'Buka pengaturan',
    allowFirewall: 'Izinkan di firewall',

    noWindowMac: 'Jendela macOS tidak muncul, atau Anda menekan “Jangan Izinkan”? Buka pengaturan dan nyalakan DuoWave.',
    stepsMicrophoneWindows: 'Di Pengaturan, nyalakan “Akses mikrofon” dan “Izinkan aplikasi desktop mengakses mikrofon Anda”.',
    stepsNetworkWindows: 'Buka jaringan tempat komputer ini terhubung dan pilih “Jaringan pribadi”.',
    stepsFirewall: 'Windows akan meminta izin administrator.',
    stepsFirewallLinux: 'Sistem akan meminta kata sandi Anda. DuoWave membuka port dan pencarian perangkatnya hanya untuk jaringan rumah.',
    notHere: 'Tombolnya hanya berfungsi di aplikasi DuoWave di komputer ini.',
    notHere__mac: 'Tombolnya hanya berfungsi di aplikasi DuoWave di Mac ini.',
    failed: 'Itu tidak berhasil. Coba lagi.',

    pictureCaption: 'Beginilah tampilan jendela macOS. Tekan “Izinkan” di dalamnya.',
    promptLocalNetwork: 'Izinkan “DuoWave” menemukan perangkat di jaringan lokal?',
    promptLocalNetworkBody: 'Gateway menemukan speaker di jaringan rumah Anda dan mengajaknya berbicara.',
    promptMicrophone: '“DuoWave” ingin mengakses Mikrofon.',
    promptMicrophoneBody: 'DuoWave mendengar Anda saat Anda menekan “Bicara” atau tombol bicara, dan merekam suara Anda untuk suara milik Anda sendiri.',
    promptDeny: 'Jangan Izinkan',
    promptAllow: 'Izinkan',
    guideIn: 'Di Pengaturan Sistem, buka',
    guideFind: 'Temukan DuoWave dan nyalakan.',

    guideMicrophone: 'Mikrofon',
    guideLocalNetwork: 'Jaringan Lokal',
    guideNotifications: 'Notifikasi',
    guideAccessibility: 'Aksesibilitas',
    guideScreenRecording: 'Rekaman Layar & Audio Sistem',
    guideDoneTitle: 'Selesai',
    guideDone: 'Anda bisa menutup pengaturan.',
    guideClose: 'Tutup petunjuk',

    sectionTitle: 'Izin di komputer ini',
    sectionTitle__mac: 'Izin di Mac ini',
    sectionAbout: 'Yang harus diizinkan sistem untuk DuoWave. Centangnya memperbarui diri sendiri.',
    sectionEmpty: 'Tidak ada yang perlu diizinkan di komputer ini.',

    micForComputer: 'Komputer akan mendengar Anda sendiri. Izinkan mikrofon.',
};

export default id;

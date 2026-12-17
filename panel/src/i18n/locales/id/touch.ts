// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { other: 'langkah' });

const id: PartialTranslation<typeof ru> = {
    reading: 'Membaca…',
    notHere: 'Kontrol layar bekerja di aplikasi DuoWave pada Mac dengan Apple silicon.',

    // Model
    modelSection: 'Model',
    modelTitle: 'Dexter-1',
    phaseOff: 'Nonaktif',
    phaseMissing: 'Belum diunduh',
    phaseInstalling: 'Mengunduh',
    phaseReady: 'Terunduh, tidur sampai ada perintah',
    onDisk: (size: string) => `${size} di disk`,
    phaseStarting: 'Memulai',
    phaseRunning: 'Berjalan',
    sleepTitle: 'Model tidur',
    sleepSub: 'Model yang tidur mengembalikan sekitar 4,2 GB ingatan; perintah pertama setelah tidur menunggu model menyala, sampai semenit.',
    sleepNeverSub: 'Model tidak pernah tidur dan memegang sekitar 4,2 GB ingatan, jadi perintah langsung dimulai.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Setelah ${minutes} mnt tanpa perintah` : `Setelah ${minutes / 60} jam tanpa perintah`),
    sleepNever: 'Tidak pernah',
    phaseFailed: 'Gagal menyala',
    download: (size: string) => `Unduh, ${size}`,
    phaseOutdated: 'Versi baru sudah tersedia',
    update: (size: string) => `Perbarui, ${size}`,
    updateNote: (size: string) => `Versi baru Dexter sudah tersedia. Modelnya sudah di disk: hanya programnya yang diunduh, ${size}.`,
    cancel: 'Batal',
    retry: 'Coba lagi',
    stepChecking: 'Memeriksa komputer',
    stepServer: "Menyiapkan lingkungan server Dexter",
    stepClient: "Menyiapkan lingkungan klien Dexter",
    stepModel: (got: string, total: string) => `Mengunduh model: ${got} dari ${total}`,
    stepVerifying: 'Memeriksa file',
    downloadNote: (size: string) =>
        `Hanya Dexter-1 dan lingkungannya yang diunduh, ${size}. Pendengaran, suara, dan pemikiran tetap yang sudah dipilih di DuoWave. Selagi bekerja, model memakai sekitar 4,2 GB ingatan; tanpa perintah ia tidur — kapan, dipilih di bawah.`,
    machine: (chip: string, memory: number) => `${chip}, ingatan ${memory} GB`,
    machineChip: 'Mac',
    checkAgain: 'Periksa lagi',
    notThisMac: 'Tidak di komputer ini: kontrol layar butuh Mac dengan Apple silicon.',
    lowMemory: 'Ingatan kurang: butuh 8 GB atau lebih.',
    tightOn: 'Tetap nyalakan',
    tightText: (memory: number) => `Ingatan pas-pasan, ${memory} GB: kontrol layar akan menyala, tapi program lain akan terasa lebih berat.`,
    paused: 'Server Dexter jatuh tiga kali dalam lima menit dan menunggu.',
    remove: 'Hapus model',
    removeAsk: 'Hapus model Dexter-1?',
    removeText: 'Model dan lingkungannya dihapus. Hanya mengunduh ulang yang mengembalikannya.',

    // Permissions
    permissionsSection: 'Izin macOS',
    accessibility: 'Aksesibilitas',
    accessibilitySub: 'Mengklik dan mengetik di program lain.',
    screen: 'Rekaman Layar',
    screenSub: 'Melihat layar untuk tahu ke mana harus klik.',
    allowed: 'Diizinkan',
    allow: 'Izinkan',
    permissionHint: 'Jika sistem tidak bertanya, nyalakan DuoWave di «Pengaturan Sistem» yang terbuka. Rekaman Layar mungkin baru bekerja setelah DuoWave dimulai ulang.',

    // Shared with DuoWave
    sharedSection: 'Dibagikan dengan DuoWave',
    thinkingTitle: 'Pemikiran untuk layar',
    thinkingNone: 'Belum ada model: pilih di «Model».',
    online: 'lewat internet',
    noPictures: 'Model ini tidak melihat gambar. Kontrol layar butuh model yang bisa.',
    hearingVoice: 'Pendengaran dan suara jawaban',
    hearingVoiceSub: 'Sama seperti di «Suara dan pendengaran».',
    open: 'Buka',

    // How to call it
    callSection: 'Cara memanggil',
    keyTitle: 'Kunci sendiri',
    keySub: 'Tahan dan bicara: frasa langsung jadi perintah untuk layar.',
    keyChange: 'Ubah',
    keyTaken: 'Kunci ini dipegang program lain: pilih yang lain.',
    keyUnreadable: 'Ini tidak terbaca sebagai kunci: pilih yang lain.',
    voiceTitle: 'Dengan suara',
    voiceSub: 'Mulai dengan «Di komputer»: «Di komputer, buka Notes». Atau tekan «Kontrol dengan suara»: setiap frasa jadi perintah sampai Anda bilang «cukup».',
    listen: 'Kontrol dengan suara',
    listeningTitle: 'Mendengarkan perintah',
    listeningSub: 'Setiap frasa adalah perintah untuk layar. Bilang «cukup» atau tekan tombolnya untuk selesai.',
    listenStop: 'Cukup',
    listenOnTitle: 'Tetap mendengarkan setelah perintah',
    listenOnSub: 'Setelah perintah dengan suara, mikrofon tetap menyala. Selama layar bekerja, Anda bisa mengoreksinya, bertanya «sedang apa?» atau bilang «lalu …». Bilang «cukup» untuk selesai.',
    aloudTitle: 'Jawab dengan suara',
    aloudSub: 'Layar mengucapkan jawabannya. Jika dimatikan, jawaban tampil di pulau, dan notifikasi memberi tahu saat pekerjaan selesai.',
    commandTitle: 'Atau tulis',
    commandPlaceholder: 'Contoh: buka Notes dan buat catatan «Beli roti»',
    commandGo: 'Lakukan',
    commandTry: 'Coba tanpa menekan',
    commandTryHint: 'Satu langkah di layar sungguhan: yang akan ditekan model ditandai di layar, tidak ada yang ditekan',

    // Safety
    safetySection: 'Keamanan',
    mayTitle: 'Yang boleh di layar',
    maySub: 'Mengirim, membeli, atau menghapus: hanya dengan ya Anda.',
    whoTitle: 'Siapa yang boleh memanggil dengan suara',
    whoValue: 'Hanya Anda',
    whoStations: 'Anda dan speaker rumah',
    whoSub: 'Dari Mac ini: dengan kunci sendiri, tombol, dan kata «Di komputer …». Tidak dari speaker.',
    whoStationsSub: 'Dari Mac ini dan speaker rumah: «Alice, di komputer …».',
    whoStationsWarn: 'Suara belum dibedakan: siapa pun di dekat speaker bisa memberi perintah ke layar.',
    phonesTitle: 'Ponsel',
    phonesSub: "Perintah suara untuk layar dari ponsel rumah, di rumah dan di luar. Mengirim, membeli, atau menghapus hanya di Mac ini.",

    // A work acts
    actingTitle: 'DuoWave mengendalikan layar',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} selesai` : line),
    actingStarted: 'Memulai',
    stop: 'Hentikan',
    escapeHint: 'Escape atau mouse Anda juga menghentikannya.',

    // The rights sheet
    rightAct: 'Klik dan ketik',
    rightActSub: 'Di aplikasi yang tidak punya aturan sendiri di bawah.',
    rightOpen: 'Buka aplikasi',
    rightDangerous: 'Kirim, beli, hapus',
    rightDangerousSub: 'Hanya dengan «ya» Anda di jendela DuoWave: tidak pernah dengan suara, tidak pernah di pulau.',
    rightOnline: 'Tunjukkan layar ke model lewat internet',
    rightOnlineSub: 'Saat pemikiran berjalan di luar Mac ini, tangkapan layar dikirim ke sana.',
    passwords: 'Kata sandi dan data kartu',
    passwordsSub: 'Hanya Anda yang mengetiknya.',
    never: 'Tidak pernah',
    appsTitle: 'Aplikasi',
    appsNone: 'Aturan muncul di sini setelah Anda menjawab «Selalu» untuk pertanyaan «Klik dan ketik di …?». Pertanyaan itu muncul saat «Klik dan ketik» berisi «Tanya».',
    appRemove: 'Hapus',
    neverApps: 'DuoWave, Akses Rantai Kunci, dan Kata Sandi: tidak pernah, apa pun yang tertulis di lembar ini.',
    limitsTitle: 'Batas',
    steps: 'Langkah per satu perintah',
    minutes: 'Menit per satu perintah',

    // The key
    keyWindow: 'Kunci kontrol layar',
    keyRecord: 'Rekam',
    keyPress: 'Tekan kombinasinya',
    keyCancel: 'Batal',
    keyNeedsModifier: 'Butuh kombinasi dengan ⌃, ⌥, atau ⌘.',
    keyUnknown: 'Kunci ini tidak bisa dipakai.',
    keyDefault: (label: string) => `Seperti sebelumnya: ${label}`,
    keyHint: 'Tahan selagi Anda bicara. Lepaskan, dan DuoWave mulai.',

    // The switch
    onTitle: 'Kontrol layar di Mac ini',
    onSub: 'DuoWave mengklik dan mengetik di layar sesuai perintah Anda. Model Dexter-1 berjalan di Mac ini.',
    experimental: 'Fitur eksperimental',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Langkah perintah',
    notesTitle: 'Catatan untuk aplikasi',
    notesSub: 'Petunjuk yang dibaca DuoWave selagi bekerja di aplikasi.',
    notesHint: 'Setiap baris satu catatan, maksimal lima per aplikasi. Catatan tidak menggantikan pertanyaan «Yang boleh di layar».',
    notesNoApps: 'Aplikasi muncul di sini setelah DuoWave bekerja di dalamnya dan Anda menjawab «Selalu».',
    notesPlaceholder: 'Contoh: balas hanya di obrolan pribadi',
    notesSave: 'Simpan',
    notesCancel: 'Batal',
    notesDelete: 'Hapus catatan',
    notesWith: 'Dengan catatan',
    notesAdd: 'Tambah aplikasi',
    notesPick: 'Pilih aplikasi',
    // The layer over the screen: the question in place
};

export default id;

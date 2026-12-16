// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { other: 'potongan' });

const id: PartialTranslation<typeof ru> = {
    reading: 'Membaca rapat',
    notHere: 'Rapat direkam di aplikasi DuoWave di komputer ini.',

    recordSection: 'Perekaman',
    start: 'Mulai merekam',
    startSub: 'Mikrofon Anda dan suara komputer, yaitu suara orang lain di panggilan, ikut direkam. Transkrip dibuat sambil berjalan.',
    startSubMic: 'Mikrofon Anda direkam. Transkrip dibuat sambil berjalan.',
    stop: 'Berhenti',
    recording: 'Merekam',
    microphone: (name: string) => `Mikrofon: ${name}`,
    fellBack: 'Mikrofon yang dipilih tidak ada, mikrofon otomatis yang mendengarkan.',
    withSystem: 'Suara komputer juga direkam.',
    withoutSystem: 'Suara komputer tidak direkam, hanya mikrofon.',
    finishing: (left: number) => (left > 0 ? `Menyelesaikan transkrip: tersisa ${left} ${pieces(left)}.` : 'Menyimpan rapat.'),
    waitingWords: 'Kata-kata muncul di sini begitu dikenali.',
    missed: (n: number) => `${n} ${pieces(n)} tidak dikenali. Suaranya ada di rekaman.`,
    micStopped: (problem: string) => `Mikrofon berhenti mendengarkan: ${problem}`,
    systemStopped: (problem: string) => `Suara komputer berhenti direkam: ${problem}`,
    savingFailed: (problem: string) => `Rekaman tidak tersimpan ke disk: ${problem}`,
    you: 'Anda',
    others: 'Orang lain',

    settingsSection: 'Cara merekam',
    systemSound: 'Suara komputer',
    systemSoundSub: 'Suara orang lain di Zoom, Meet, Telegram, dan panggilan lainnya. Tanpa ini hanya mikrofon Anda yang direkam.',
    systemSoundMac: 'Mac bisa merekam suaranya sendiri mulai macOS 14.6. Di Mac ini hanya mikrofon yang direkam.',
    systemSoundLinux: 'Di Linux suara komputer belum bisa direkam. Hanya mikrofon yang direkam.',
    systemSoundNo: 'Komputer ini tidak bisa merekam suaranya sendiri. Hanya mikrofon yang direkam.',
    systemSoundAsk: 'Pertama kali, macOS akan meminta izin untuk merekam suara komputer.',
    languageTitle: 'Bahasa rapat',
    languageSub: 'Bahasa yang dipakai orang. Catatan juga ditulis dalam bahasa itu.',
    hearingTitle: 'Yang mengenali',
    hearingNote: 'Suara dikirim ke cloud hanya jika cloud yang dipilih.',
    micTitle: 'Mikrofon',

    notesSection: 'Catatan',
    templateTitle: 'Jenis catatan',
    templateSub: 'Bagaimana Thinking merangkum rapat: apa yang dibicarakan, apa yang diputuskan, siapa mengerjakan apa.',
    templates: {
        standard_meeting: 'Rapat biasa',
        daily_standup: 'Stand-up harian',
        project_sync: 'Sinkronisasi proyek',
        retrospective: 'Retrospektif',
        client_call: 'Panggilan klien',
    },
    notesAtEnd: 'Catatan langsung setelah rapat',
    notesAtEndSub: 'Jika tidak, catatan dibuat lewat “Buat catatan” di rapat.',
    writer: (model: string) => `Catatan ditulis oleh Thinking: ${model}.`,
    writerAny: 'Catatan ditulis oleh Thinking.',
    writerCloud: 'Ini model cloud: transkrip dikirim ke sana untuk dibuat catatan.',
    writerNone: 'Catatan ditulis oleh Thinking, dan belum diatur.',
    openModel: 'Buka “Model”',

    listSection: 'Rapat yang direkam',
    listEmpty: 'Belum ada rapat. Mulai merekam saat panggilan dimulai.',
    untitled: (when: string) => `Rapat ${when}`,
    minutes: (n: number) => `${n} mnt`,
    stateCut: 'Terputus',
    stateRecording: 'Merekam',
    notesChip: 'Catatan',
    writingChip: 'Menulis catatan',
    kept: 'Suara, transkrip, dan catatan disimpan di komputer ini, di folder data DuoWave.',

    back: 'Rapat',
    notFound: 'Rapat itu tidak ada.',
    cut: 'Rekaman terputus: aplikasi tertutup sebelum selesai. Semua sampai titik simpan terakhir tetap tersimpan.',
    makeNotes: 'Buat catatan',
    remakeNotes: 'Buat ulang',
    writingNotes: 'Menulis catatan…',
    noNotes: 'Belum ada catatan.',
    notesFailed: (problem: string) => `Catatan gagal dibuat: ${problem}`,
    copyNotes: 'Salin',
    copied: 'Disalin',
    transcript: 'Transkrip',
    transcriptEmpty: 'Tidak ada kata-kata dalam rapat itu.',
    reveal: (mac: boolean) => (mac ? 'Tampilkan di Finder' : 'Tampilkan di folder'),
    remove: 'Hapus rapat',
    removeTitle: 'Hapus rapat?',
    removeText: 'Suara, transkrip, dan catatan dihapus dari komputer ini. Tidak bisa dikembalikan.',
    removeYes: 'Hapus',
};

export default id;

// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { other: 'percakapan' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Tidur manual · ${day}, ${time}`,
    nightAt: (day: string) => `Malam ${day}`,
    running: 'Berjalan…',
    rolledBack: 'Dikembalikan. Semua yang dilakukannya sudah kembali seperti semula.',
    didNothing: 'Tidak melakukan apa pun.',
    stateDone: 'selesai',
    stateNothing: 'tanpa pekerjaan',
    stateWaiting: 'menunggu',
    stateFailed: 'gagal',
    orderMerge: (said: string) => `Duplikat digabung: ${said}`,
    orderClose: (said: string) => `Tidak lagi begitu: ${said}`,
    orderPast: (said: string) => `Dipindah ke riwayat: ${said}`,
    orderDate: (said: string) => `Tanggal menggantikan “besok”: ${said}`,
    orderAlias: (summary: string) => `Nama lain: ${summary}`,
    orderImportance: (said: string) => `Tingkat penting dihitung ulang: ${said}`,
    orderRewrite: (said: string) => `Ditulis ulang: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `Buku harian: ${name} · ${day}`,
    homeSummary: (day: string) => `Ringkasan hari untuk rumah · ${day}`,

    offTitle: 'Refleksi dimatikan',
    offAbout:
        'Nyalakan, dan pada malam hari ingatan memikirkan percakapan seharian: menggabungkan duplikat, menutup yang usang, dan menulis ringkasan hari. Pagi harinya laporannya ada di sini, dan setiap perubahan bisa dibatalkan.',
    turnOn: 'Nyalakan',
    nights: 'Malam-malam',
    sleeping: 'Tidur…',
    runNow: 'Jalankan tidur sekarang',
    sleepAt: (time: string, owner: string) => `Tidur dimulai pukul ${time} menurut jam ${owner}, jika ada bagian yang menyala dan punya pekerjaan.`,
    sleepingNow: 'Tidur berjalan sekarang.',
    pendingList: (n: number) => `Menunggu refleksi: ${conversations(n)}.`,
    pickModel: 'Pilih model ingatan',
    reading: 'Membaca…',
    noNights: 'Belum ada malam. Malam tanpa percakapan berlalu tanpa pekerjaan.',
    unfinished: 'belum selesai',

    nightTitle: 'Malam',
    rollbackTitle: 'Kembalikan malam ini?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Semua yang dilakukan malam ini kembali seperti semula, dan yang dibaca malam ini akan dibaca lagi malam berikutnya.'
            : parts.length === 1
              ? `Semua yang dilakukan bagian tidur “${parts[0]}” malam ini kembali seperti semula, dan yang dibacanya akan dibaca lagi malam berikutnya.`
              : `Semua yang dilakukan bagian tidur ${formatList(parts.map((part) => `“${part}”`))} malam ini kembali seperti semula, dan yang mereka baca akan dibaca lagi malam berikutnya.`,
    rollbackOk: 'Kembalikan',
    undone: 'dibatalkan',
    undo: 'Batalkan',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `sejak ${from}`,
    headManual: (day: string) => `Tidur manual, ${day}`,
    headNight: (day: string) => `Malam ${day}`,
    runningSpan: (span: string) => `Berjalan ${span}`,
    attempts: (n: number) => `percobaan: ${n}`,
    thought: (n: number) => `dipikirkan: ${conversations(n)}`,
    rollBackNight: 'Kembalikan malam ini',
    rolledBackAt: (time: string) =>
        `Malam itu dikembalikan pukul ${time}. Semua yang dilakukannya sudah kembali seperti semula, dan yang dibaca malam itu akan dibaca lagi malam berikutnya.`,
    parts: 'Bagian tidur',
    partsRunning: 'Bagian tidur masih bekerja…',
    partsSilent: 'Bagian tidur tidak mengatakan apa pun.',
    orderGroup: (n: number) => `Urutan · ${n}`,
    lessonsGroup: (n: number) => `Pelajaran pekerjaan · ${n}`,
    lessonsAbout: 'Pelajaran dipakai di pekerjaan folder hanya setelah diterima. Yang ditolak tidak pernah diusulkan lagi.',
    lessonAccept: 'Terima',
    lessonReject: 'Tolak',
    lessonWaits: 'menunggu keputusan',
    lessonAccepted: 'diterima',
    lessonRejected: 'ditolak',
    lessonClosed: 'tidak lagi begitu',
    lessonNoFolder: 'foldernya sudah tidak ada',
    notesGroup: (n: number) => `Ringkasan hari · ${n}`,
    summaryOrDiary: 'Ringkasan atau buku harian',
    nextStep: 'Kesimpulan, pelajaran para karakter, dan rencana besok muncul pada langkah refleksi berikutnya.',

    cloudTitle: 'Berpikir di cloud?',
    cloudText: (title: string) => `Percakapan yang dipikirkan ingatan akan dikirim ke ${title}. Model di rumah bisa melakukannya tanpa itu.`,
    cloudOk: 'Izinkan',
    brainName: 'model jawaban',
    nowThinking: (title: string, model: string, where: string) => `Sekarang berpikir ${title}, ${model}, ${where}`,
    whereCloud: 'di cloud. Yang dipikirkan dikirim ke sana.',
    whereHome: 'di rumah. Tidak ada yang keluar.',
    noHomeModel: 'Tidak ada model di rumah, jadi ingatan menunggu. Pilih model cloud di daftar atau tambahkan di rumah.',
    noBrainModel: 'Belum ada model yang dipilih di halaman “Model”, jadi ingatan menunggu.',
    modelGone: 'Model ini sudah tidak ada di halaman “Model”, jadi ingatan menunggu. Pilih yang lain.',
    modelTitle: 'Model ingatan',
    modelAbout:
        'Berpikir untuk ingatan: refleksi pada malam hari, lalu menelaah percakapan. Dipilih terpisah dari model jawaban, di rumah atau di cloud.',
    addHomeModel: 'Model di rumah ditambahkan di halaman “Model”: Ollama atau LM Studio di komputer ini.',
    optionHome: 'Sendiri, di rumah',
    optionHomeIs: (title: string, model: string) => `Sendiri, di rumah: ${title}, ${model}`,
    optionBrain: 'Sama dengan model jawaban',
    optionBrainIs: (title: string, model: string) => `Sama dengan model jawaban: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'Di rumah',
    groupCloud: 'Di cloud',
    notInBrain: (model: string) => `${model}: tidak ada di halaman “Model”`,

    settingsTitle: 'Tidur dan refleksi',
    waitingHere: 'Menunggu model ingatan. Pilih di atas, di “Cara mengingat”.',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Model ingatan ${title}, ${model}, berpikir ${cloud ? 'di cloud' : 'di rumah'}.`,
    sleepLabel: 'Tidur',
    sleepAbout: (owner: string, zone: string | null) =>
        `Pada malam hari, di jam sepi menurut jam ${owner}${zone ? ` (${zone})` : ''}, jika ada bagian yang menyala dan punya pekerjaan.`,
    sleepTimeLabel: 'Waktu tidur',
    runNowTitle: 'Tidur sekarang',
    runNowAbout: 'Jalankan tidur tanpa menunggu malam.',
    runShort: 'Jalankan',
    reflection: 'Refleksi',
    reflectionDefault: 'Mati secara bawaan.',
    reflectionAbout:
        'Pada malam hari memikirkan percakapan seharian. Pagi harinya laporannya ada di “Semalam”, setiap perubahan bisa dibatalkan, dan seluruh malam bisa dikembalikan.',
    partOrder: 'Urutan',
    partOrderAbout:
        'Menggabungkan duplikat, menutup yang usang, menghubungkan nama lain, mengubah “besok” jadi tanggal, memindahkan yang lampau ke riwayat, dan menghitung ulang tingkat penting.',
    partDay: 'Ringkasan hari',
    partDayAbout: 'Menulis ringkasan singkat untuk rumah dan entri di buku harian karakter yang berbicara, dengan suaranya.',
    workLessons: 'Pelajaran pekerjaan',
    workLessonsDefault: 'Mati secara bawaan.',
    workLessonsAbout:
        'Pada malam hari membaca apa yang terjadi di folder pekerjaan siang itu dan mengusulkan pelajaran: bagaimana tes dijalankan di sini, di mana jebakannya, apa yang diperbaiki orang. Pagi harinya diterima atau ditolak di “Semalam”.',
    senseLessons: 'Sense belajar',
    senseLessonsDefault: 'Mati secara bawaan.',
    senseLessonsAbout:
        'Pada malam hari melihat di log peristiwa di mana Anda memperbaiki Sense dan jendela percakapan, lalu mengusulkan contoh dan pergeseran ambang. Semua itu diterima di Pengaturan → Sense.',
    senseGroup: (n: number) => `Sense belajar · ${n}`,
    senseAbout: 'Yang ditemukan dipakai hanya setelah diterima di Pengaturan → Sense (atau dengan “Terapkan sendiri” di sana).',
    senseStates: {
        proposed: 'menunggu keputusan',
        applied: 'dipakai',
        rejected: 'ditolak',
        removed: 'dihapus',
        reset: 'dikembalikan seperti semula',
        rolled_back: 'dikembalikan',
        gone: 'tidak lagi disimpan',
    },
    senseWindow: 'jendela',
    nextStepShort: 'Kesimpulan, pelajaran para karakter, dan rencana besok muncul pada langkah berikutnya.',
};

export default words;

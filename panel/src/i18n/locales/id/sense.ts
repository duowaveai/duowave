// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const id: PartialTranslation<typeof ru> = {
    reading: 'Membaca…',
    // «How it learns»
    learnTitle: 'Cara belajarnya',
    learn: 'Belajar di malam hari',
    learnAbout:
        'Di malam hari, tidur melihat catatan kejadian untuk mencari di mana Anda mengoreksi Sense atau jendela percakapan, lalu menemukan contoh dan pergeseran ambang — dengan aturan sederhana, tanpa model. Tidur bisa dimulai sekarang di Ingatan → Tidur.',
    learnOff: 'Nonaktif: Sense memutuskan seperti yang tertulis di kode.',
    apply: 'Terapkan sendiri',
    applyAbout: 'Hasil tidur langsung dipakai, dan bisa dihapus di sini. Nonaktif — masing-masing menunggu “Terima”.',
    onlySee: 'Hanya yang berhak mengubah pengaturan yang bisa mengubah ini.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Menunggu keputusan · ${n}`,
    waitingAbout: 'Sampai diterima, Sense tidak memakainya.',
    accept: 'Terima',
    reject: 'Tolak',
    acceptAll: 'Terima semua',
    rejectAll: 'Tolak semua',
    // «In use»
    inUseTitle: 'Dipakai',
    noneInUse: 'Belum ada: Sense memutuskan seperti yang tertulis di kode.',
    remove: 'Hapus',
    reset: 'Kembalikan seperti semula',
    resetTitle: 'Kembalikan seperti semula?',
    resetText:
        'Semua contoh dan pergeseran ambang yang dipakai sekarang akan dihapus, dan Sense memutuskan seperti yang tertulis di kode lagi. Yang menunggu keputusan tetap ada.',
    resetOk: 'Kembalikan',
    // An example
    forSense: 'Sense',
    forWindow: 'Jendela percakapan',
    rights: {
        self: 'menjawab sendiri',
        new: 'tugas baru untuk agen',
        work: 'ke pekerjaan yang dimaksud',
        take: 'dikatakan ke rumah: ambil',
    },
    whys: {
        undone: 'tugasnya langsung dihentikan',
        moved: 'kata-katanya dipindah ke pekerjaan lain',
        gave_away: 'wajahnya sendiri menyerahkan tugasnya',
        asked_agent: 'agennya diminta',
        again: 'diulang dengan kata pengaktif',
    },
    // Thresholds
    thresholdsTitle: 'Ambang',
    thresholdsAbout:
        'Satu tidur menggeser ambang paling banyak 0,05, dan hanya setelah 20 keputusan sejak pergeseran terakhirnya: pilihan salah di atas ambang menaikkannya, jawaban “sendiri” yang dikoreksi sedikit di bawahnya menurunkannya.',
    keys: {
        agent: 'Serahkan ke agen',
        small: (lang: string) => `Model kecil · ${lang}`,
        seat: (lang: string) => `Kursi Sense · ${lang}`,
    },
    keyAbout: {
        agent: 'Seberapa yakin Sense harusnya untuk menyerahkan tugas ke agen sendiri.',
        small: 'Seberapa yakin model kecil harusnya agar jawabannya berlaku.',
        seat: 'Seberapa yakin model kursi Sense harusnya agar jawabannya berlaku.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · di kode ${code}` : `${now}, seperti di kode`),
    bounds: (min: string, max: string) => `dari ${min} sampai ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `salah di atas ambang: ${wrong}, dikoreksi di bawahnya: ${missed}, keputusan: ${decisions}`,
    removeMove: (then: string) => `Hapus — kembali ke ${then}`,
    // «Last 7 days»
    weekTitle: '7 hari terakhir',
    weekAbout: 'Dari catatan kejadian.',
    picks: 'Ke mana kata-kata pergi',
    by: {
        sense: 'Sense',
        face: 'Wajah',
        reader: 'Pembacaan frasa',
        rules: 'Aturan',
    },
    decisions: 'Keputusan Sense',
    corrections: 'Koreksi',
    moved: 'Kata-kata dipindah',
    receipts: 'Bilang “selesai” tanpa bukti',
    offers: 'Menawarkan diserahkan ke agen',
    offersLine: (yes: number, no: number, late: number) => `ya ${yes} · tidak ${no} · terlambat ${late}`,
    window: 'Jendela percakapan',
    windowLine: (taken: number, dropped: number, missed: number) => `diambil ${taken} · tidak diambil ${dropped} · salah ${missed}`,
};

export default id;

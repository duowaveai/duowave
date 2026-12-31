// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const id: PartialTranslation<typeof ru> = {
    title1: 'Semua yang bisa',
    title2: 'Anda tambahkan ke DuoWave',
    about: 'Toko di dalam DuoWave: karakter, suara, kepribadian, dan aplikasi. Semua dipasang dan dihapus dengan satu ketukan.',
    checkSigned: 'Katalog hanya berisi item yang sudah diperiksa. Setiap aplikasi menunjukkan apa yang bisa diaksesnya dan di mana ia berjalan.',
    checkUpdates: 'Pembaruan datang sendiri; jumlahnya terlihat di “Aplikasi”.',
    checkSources: 'Sumber Anda sendiri: umpan dari penulis lain ditambahkan lewat tautan.',
    ownLine: 'Tidak ada di katalog? Katakan apa yang Anda butuhkan dan DuoWave membuat aplikasinya sendiri, seperti ular di langkah sebelumnya.',
    open: 'Buka katalog',
    tabsLabel: 'Apa yang ditampilkan',
    tabs: {
        apps: 'Aplikasi',
        chars: 'Karakter',
        voices: 'Suara',
        manners: 'Kepribadian',
    },
    abouts: {
        apps: 'Aplikasi adalah widget di layar utama, keahlian suara, dan jendela. Masing-masing menunjukkan di mana ia berjalan: di speaker, di komputer, atau daring.',
        chars: 'Karakter adalah kepribadian dan suara sekaligus. Menggantinya langsung mengubah siapa yang menjawab; ingatan rumah tetap dipakai bersama.',
        voices: 'Suara bisa dipasang sendiri dan diberikan ke karakter mana pun. Ketuk untuk mendengarkan.',
        manners: 'Kepribadian adalah cara karakter berbicara: gaya, panjang jawaban, dan apa yang diingatnya. Contoh di bawah untuk gambaran.',
    },
    install: 'Pasang',
    installing: 'Memasang…',
    installed: 'Terpasang ✓',
    update: 'Perbarui',
    switchOn: 'Nyalakan',
    make: 'Buat',
    chipRecommended: 'disarankan',
    wordLine: (word: string) => `Kata: “${word}”`,
    chipSoon: 'segera',
    chipHave: 'tersedia',
    chipExample: 'contoh',
    chipUpdate: 'pembaruan',
    chipBoth: 'di speaker dan komputer',
    reading: 'Membaca katalog…',
    noApps: 'Katalog belum punya aplikasi untuk rumah ini — Anda bisa membuat sendiri: “Buat sendiri”.',
    noChars: 'Katalog belum punya karakter — tambahkan lewat undangan atau buat sendiri di “Karakter”.',
    more: (count: number) => `${count} lagi di katalog.`,
    examples: {
        own: { t: 'Buat sendiri', s: 'Jelaskan apa yang Anda butuhkan: widget, keahlian, atau jendela. Bengkel akan membuat dan menunjukkannya.' },
        vEn: { t: 'Suara bahasa Inggris', s: 'Suara untuk bahasa Inggris: karakter menjawab dalam bahasa yang Anda pakai saat bertanya.' },
        vOwn: { t: 'Suara Anda sendiri', s: 'Suara dari sampel rekaman, dibuat di lab suara di komputer ini.',
        s__mac: 'Suara dari sampel rekaman, dibuat di lab suara di Mac ini.' },
        mShort: { t: 'Singkat dan tepat', s: 'Satu atau dua kalimat, tanpa basa-basi. “Berapa lama ke kantor?” “22 menit.”' },
        mNanny: { t: 'Pengasuh', s: 'Lembut, sederhana, dan penyayang, untuk anak-anak: dongeng, “kenapa langit berwarna biru”.' },
        mTeacher: { t: 'Guru bahasa Inggris', s: 'Menjawab sekaligus mengoreksi: “harusnya I went, bukan I goed”.' },
        mCook: { t: 'Koki', s: 'Resep dari bahan yang ada di rumah, dan mengingat siapa yang tidak makan apa.' },
        mCoach: { t: 'Pelatih', s: 'Mendorong Anda, menghitung set dan istirahat, memuji saat pantas.' },
        mOwn: { t: 'Kepribadian Anda sendiri', s: 'Jelaskan dengan kata-kata bagaimana karakter seharusnya, dengan suara apa pun.' },
    },
};

export default id;

// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const id: PartialTranslation<typeof ru> = {
    title: 'Coba katakan',
    howComputer: 'Ucapkan sendiri atau ketuk satu baris — saya tunjukkan bentuknya. Selagi DuoWave bekerja, Anda tetap bisa bicara.',
    howStation: 'Ucapkan ke speaker — hasilnya muncul di sini, di layar utama. Ketuk satu baris untuk melihat bentuknya.',
    wake: { station: 'kata untuk speaker', computer: 'Deevi' },
    readyTitle: 'Belum semuanya siap',
    setupInstalling: (title: string, done: number, total: number) => `${title} masih dipasang: ${done} dari ${total} selesai.`,
    setupWakeMeanwhile: (wake: string) => `Sementara itu, ucapkan “${wake}”.`,
    setupWordWaits: (word: string) => `Kata “${word}” baru berfungsi setelah Anda memilih Berpikir: kata itu hanya terdengar di mode “Speaker + AI Anda”.`,
    setupNoThinking: (name: string) => `Karakter “${name}” sudah dipilih, tapi untuk sementara speaker yang menjawab. Ia baru berbicara setelah Anda memilih Berpikir.`,
    setupVoiceAway: (name: string) => `Suara “${name}” hanya diputar dari komputer Turbo. Selama belum ada, jawaban memakai suara speaker.`,
    ask: (name: string, text: string) => `“${name}, ${text}”`,

    keyAlt: '⌥',
    keySpace: 'Spasi',
    keyBody: 'Tahan dan bicara, lepaskan dan DuoWave berpikir. Atau pakai tombol hijau muda di dock.',
    stationChip: (name: string) => `“${name}, …”`,
    stationBody: 'Bicara ke speaker seperti biasa. Apa pun yang selesai muncul di sini, di layar utama.',

    stageLabel: 'Cara kerjanya',
    again: 'Lagi',

    demos: {
        widget: { phrase: 'buat widget kurs dolar', kind: 'widget dalam semenit — lalu Anda bisa bicara padanya' },
        game: { phrase: 'buat game — ular neon', kind: 'game dari deskripsi — terbuka di jendela' },
        search: { phrase: 'cari film apa yang tayang di bioskop', kind: 'pencarian web — dijawab dengan suara dan kartu' },
        memory: { phrase: 'ingat: Mia alergi kacang', kind: 'ingatan — dipakai bersama semua karakter' },
        links: { phrase: 'apa yang kamu ingat tentang Mia?', kind: 'tautan — siapa siapa bagi siapa' },
        sleep: {
            phrase: 'apa yang kamu pelajari semalam?',
            phraseStation: 'apa yang kamu pelajari semalam?',
            kind: 'tidur — malam hari DuoWave merapikan',
        },
    },

    status: {
        hearing: 'Mendengar…',
        busy: 'Bekerja, Anda tetap bisa bicara',
        done: 'Selesai',
        thinking: 'Berpikir…',
        asleep: 'Tidur · bermimpi',
        awake: 'Terbangun',
        station: (status: string) => `Speaker · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Widget baru · menggambar…',
        name: 'Kurs dolar',
        kind: 'widget',
        price: '92,40 ₽',
        change: '▲ 0,3% hari ini',
        euro: '€',
        euroPrice: '99,80 ₽',
        euroChange: '▼ 0,1%',
        making: 'Membuat widget “Kurs dolar”…',
        ready: 'Selesai. Pasang di layar utama?',
        toDesk: 'Ke layar utama',
        tryOn: 'Coba',
        landed: 'Widget sudah di layar utama. Sekarang Anda bisa bicara padanya.',
        talk: 'tambahkan euro dan beri tahu saya kalau dolar lewat 95',
        watch: 'Euro ditambahkan. Saya awasi: akan saya beri tahu kalau dolar lewat 95 ₽',
        helpTitle: 'Anda bisa bicara ke widget',
        help1: 'kurs sekarang berapa?',
        help1Tail: ' — jawaban suara dari data terbaru',
        help2: 'buat lebih besar',
        help2Tail: ' — membuat ulang widget: versi baru mendarat di layar utama sekitar satu menit',
        help3: 'kembalikan seperti semula',
        help3Tail: ' — mengembalikan versi sebelumnya',
        helpNote: 'Kurs diperbarui sendiri; jawaban suara memakai data terbaru.',
    },

    game: {
        workshop: 'Bengkel · Ular neon',
        codeComment: '// lapangan 20×20, ular tumbuh dari makanan',
        todo1: 'Lapangan 20×20 dan makanan',
        todo2: 'Kontrol tombol panah',
        todo3: 'Skor dan rekor',
        todoCheck: 'Memeriksa apakah semuanya berfungsi…',
        name: 'Ular neon',
        score: 'Skor 3 · rekor 12',
        keys: 'Panah untuk kemudi, spasi untuk jeda',
        making: 'Membuat game “Ular neon”…',
        done: 'Selesai: game ada di Aplikasi.',
        play: 'Main',
    },

    search: {
        searching: 'Mencari di web…',
        source1: 'daftar tayang kota',
        source2: 'situs bioskop',
        source3: 'ulasan penonton',
        note: 'Nyalakan pencarian web di Aplikasi → Koneksi: Exa atau Apify — atau pilih model dengan pencarian.',
        title: 'Sedang tayang',
        sources: '3 sumber · Exa',
        film1: '“Pelabuhan Sunyi”',
        film1About: 'drama · 2 j 05 mnt',
        film2: '“Tukang Pos Bintang”',
        film2About: 'animasi · 1 j 32 mnt',
        film3: '“Feri Terakhir”',
        film3About: 'thriller · 1 j 58 mnt',
        reply: '“Ada tiga film yang tayang. Mau dengar tentang salah satunya?”',
        suggest: 'Jadikan widget “Daftar tayang”?',
        make: 'Buat',
    },

    memory: {
        saved: 'Diingat: Mia alergi kacang',
        undo: 'Urungkan',
        ask: 'apa yang harus saya masak untuk makan malam?',
        reply: '“Pasta dengan sayur dan keju — tanpa kacang, jadi aman untuk Mia. Kirim resepnya?”',
        homeTitle: 'Ingatan tersimpan di rumah Anda',
        homeBody:
            'Disimpan dan diurutkan di speaker atau komputer, bukan di cloud orang lain. Model cloud hanya menerima yang diperlukan untuk jawaban — Anda bisa melihatnya di jendela Ingatan. Agar tidak ada yang terkirim sama sekali, pilih model di komputer.',
        homeNote: 'Ingatan dipakai bersama semua karakter di rumah. Entri apa pun bisa dihapus — “lupakan soal kacang”.',
    },

    links: {
        main: 'Mia · anak perempuan',
        allergy: 'alergi kacang · baru',
        brother: 'saudara — Pete',
        cat: 'kucing Peach',
        birthday: 'ulang tahun — 3 Maret',
        infer: 'dugaan: bangun jam 7 di hari kerja',
        why: 'alasan: alarm jam 7:00 lima hari berturut-turut',
        reply: '“Mia adalah anak perempuan Anda, ia alergi kacang. Saudaranya Pete, kucingnya Peach, ulang tahunnya 3 Maret.”',
        more: 'Tautan — siapa siapa bagi siapa, dengan tanggal. Ungu adalah dugaan: terima atau tolak di jendela Ingatan.',
    },

    sleep: {
        time: '04:00 · semua di rumah tidur',
        dream: 'DuoWave bermimpi: meninjau kembali hari ini.',
        row1: 'Menggabungkan yang berulang: “Mia tidak makan kacang” dan “Mia punya alergi”',
        row2: 'Pete pindah ke sekolah baru — yang lama ditutup dengan tanggal',
        row3: '“Jumat” menjadi tanggal: 21 November',
        row4: 'Menulis ringkasan hari di buku harian',
        title: 'Semalam',
        where: 'Jendela Ingatan',
        summary: '2 yang berulang digabung · 1 fakot usang · tanggal menggantikan “Jumat”',
        infer: 'dugaan: tiap Jumat malam pizza',
        accept: 'Terima',
        reject: 'Tolak',
        note: 'Tidur tetap mati sampai Anda menyalakannya: Ingatan → Pengaturan. Setiap perubahan semalam bisa diurungkan.',
    },

    phone: {
        widget: {
            title: 'Widget “Kurs dolar” ada di layar utama',
            body: 'Lalu Anda bicara padanya: “kurs sekarang berapa?”, “tambahkan euro”, “buat lebih besar”.',
            grey: '',
        },
        game: {
            title: 'Game ada di Aplikasi',
            body: 'Terbuka di ponsel dengan kontrol geser. Untuk mengubahnya — “buat ularnya lebih cepat”.',
            grey: '',
        },
        search: {
            title: 'Kartu “Sedang tayang”',
            body: 'Tiga film dengan genre dan durasi, plus jawaban suara.',
            grey: 'Nyalakan pencarian web di Aplikasi → Koneksi: Exa atau Apify — atau model dengan pencarian.',
        },
        memory: {
            title: 'Diingat',
            body: 'Nanti, “apa yang harus saya masak untuk makan malam?” dijawab tanpa kacang.',
            grey: 'Ingatan tersimpan di rumah, di speaker atau komputer. Model cloud hanya menerima yang diperlukan untuk jawaban.',
        },
        links: {
            title: 'Mia — anak perempuan',
            body: 'Alergi kacang · saudara Pete · kucing Peach · ulang tahun 3 Maret. Dugaan: bangun jam 7 di hari kerja.',
            grey: '',
        },
        sleep: {
            title: 'Semalam',
            body: '2 yang berulang digabung, 1 fakta usang, “Jumat” menjadi tanggal. Dugaan “tiap Jumat malam pizza” — terima atau tolak.',
            grey: 'Tidur tetap mati sampai Anda menyalakannya: Ingatan → Pengaturan.',
        },
    },
};

export default id;

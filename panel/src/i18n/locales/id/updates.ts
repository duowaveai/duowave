// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

const WILL: Record<number, string> = { 2: 'Dua perangkat akan diperbarui', 3: 'Tiga perangkat akan diperbarui', 4: 'Empat perangkat akan diperbarui' };

export default {
    lead: 'Versi yang terpasang di setiap perangkat.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Versi ${version} sudah rilis`,
    urgent: (version: string) => `Pembaruan mendesak ${version}`,
    will: (names: string, _several: boolean) => `Yang akan diperbarui: ${names}`,
    willCount: (n: number) => WILL[n] ?? (n === 1 ? 'Satu perangkat akan diperbarui' : `${n} perangkat akan diperbarui`),
    now: (version: string) => `Saat ini ${version}`,
    whatsNew: 'Yang baru',
    whatsNewIn: (version: string) => `Yang baru di ${version}`,
    whatsNewHere: 'Yang baru di versi ini',
    all: 'Perbarui semua',
    one: 'Perbarui',
    onlyOwner: 'Hanya pemilik yang bisa memperbarui.',
    urgentAuto: 'Ini memperbaiki hal penting. DuoWave akan memasangnya sendiri dalam satu jam, atau Anda bisa melakukannya sekarang.',
    urgentManual: 'Ini memperbaiki hal penting. Pasanglah sesegera mungkin.',

    // An update goes
    goes: (version: string) => `Memasang ${version}`,
    doneOf: (done: number, total: number) => `${done} dari ${total}`,
    left: { mac: 'Tinggal Mac saja', computer: 'Tinggal komputer saja', speaker: 'Tinggal speaker saja' },
    inTurn: 'Perangkat diperbarui satu per satu',

    // Everything is fresh
    fresh: 'Semua sudah versi terbaru',
    version: (version: string) => `Versi ${version}`,
    newest: (checked: string) => `Tidak ada yang lebih baru. ${checked}`,
    checkedToday: (time: string) => `Diperiksa hari ini pukul ${time}`,
    checkedYesterday: (time: string) => `Diperiksa kemarin pukul ${time}`,
    checkedOn: (day: string, time: string) => `Diperiksa pada ${day} pukul ${time}`,
    checking: 'Memeriksa apakah ada versi baru',
    check: 'Periksa',
    notRead: 'Tidak bisa memeriksa versi baru',
    notReadYet: 'Versi baru belum pernah diperiksa',
    noFeed: 'Versi baru tidak diperiksa di sini',
    noFeedSub: 'Sumbernya belum ditentukan.',

    // The computer sleeps
    asleep: (name: string) => `${name} sedang tidur`,
    speakerWaits: 'Speaker menunggunya agar bisa diperbarui.',
    later: 'Pembaruan akan dimulai sendiri setelah perangkat itu bangun.',
    itself: 'Perangkat itu akan diperbarui setelah bangun.',
    wake: { mac: 'Bangunkan Mac', computer: 'Bangunkan komputer' },
    waking: 'Membangunkan…',
    notWoke: { mac: 'Mac tidak bangun. Pembaruan akan dimulai sendiri setelah Mac online.', computer: 'Komputer tidak bangun. Pembaruan akan dimulai sendiri setelah komputer online.' },
    whenAwake: 'Perbarui setelah bangun',
    callOff: 'Batalkan',

    // It did not go in
    failed: 'Versi baru tidak terpasang',
    retry: 'Coba lagi',

    // Only by hand
    byHand: 'Versi ini tidak bisa dipasang dari sini. Yang harus dilakukan tertulis di samping perangkatnya.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Perangkat sesuai urutan',
    devices: 'Perangkat',
    fromTo: (from: string, to: string) => `Dari ${from} ke ${to}`,
    only: { itself: 'Akan mengunduh versi baru', mac: 'Akan mengambil versi baru dari Mac', computer: 'Akan mengambil versi baru dari komputer' },
    first: { itself: 'Pertama, akan mengunduh versi baru', speaker: 'Pertama, akan mengunduh versi baru', mac: 'Pertama, akan mengambil versi baru dari Mac', computer: 'Pertama, akan mengambil versi baru dari komputer' },
    next: { itself: 'Berikutnya, akan mengunduh versi baru', mac: 'Berikutnya, akan mengambil versi baru dari Mac', computer: 'Berikutnya, akan mengambil versi baru dari komputer' },
    short: { first: 'Pertama', firstSpeaker: 'Pertama', next: 'Berikutnya' },
    waits: 'Menunggu giliran',
    waitsFor: { mac: 'Menunggu Mac', computer: 'Menunggu komputer' },
    downloads: 'Mengunduh versi baru',
    sends: { mac: 'Mac sedang mengirim versi baru ke speaker', computer: 'Komputer sedang mengirim versi baru ke speaker' },
    installs: 'Memasang versi baru',
    restarts: 'Memulai ulang',
    tries: 'Mencoba versi baru',
    done: 'Selesai',
    sleeps: 'Tidur',
    sleepsLater: 'Tidur, akan diperbarui setelah bangun',
    unknown: 'Offline',

    // Under the list
    willRestart: 'DuoWave akan dimulai ulang selama pembaruan.',
    willRestartEach: 'DuoWave akan dimulai ulang di setiap perangkat selama pembaruan.',
    keepOn: { mac: 'Jangan matikan Mac selama pembaruan berlangsung.', computer: 'Jangan matikan komputer selama pembaruan berlangsung.' },
    goesBack: (version: string) => `Jika versi baru tidak bisa berjalan di speaker, speaker akan kembali sendiri ke ${version}.`,
    whyFirst: { mac: 'Mac memberikan versi baru ke speaker, jadi Mac diperbarui lebih dulu.', computer: 'Komputer memberikan versi baru ke speaker, jadi komputer diperbarui lebih dulu.' },
    phoneApp: (store: string) => `Aplikasi di ponsel diperbarui lewat ${store}.`,
    trialTrying: (version: string, until: string) => `Speaker sedang mencoba versi ${version} sampai ${until}. Jika versi itu tidak bisa berjalan, speaker akan kembali sendiri ke versi sebelumnya.`,
    trialWaiting: 'Versi baru sudah lulus uji coba. DuoWave akan dimulai ulang selama beberapa detik saat speaker diam.',
    trialStuck: (version: string, why: string) => `Versi ${version} berfungsi, tetapi tidak tersimpan di speaker. ${why}`,
    trialAppsPaused: 'Aplikasi speaker dimatikan selama uji coba, lalu akan menyala lagi sendiri.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'periksa sekarang', auto: 'perbarui speaker secara otomatis', alone: { mac: 'perbarui speaker tanpa Mac', computer: 'perbarui speaker tanpa komputer' }, notes: 'yang baru di versi ini' },
    checkNow: 'Periksa sekarang',
    auto: 'Perbarui speaker secara otomatis',
    autoSub: { mac: 'Setelah diperbarui, Mac sendiri yang memberikan versi baru ke speaker', computer: 'Setelah diperbarui, komputer sendiri yang memberikan versi baru ke speaker' },
    alone: { mac: 'Perbarui speaker tanpa Mac', computer: 'Perbarui speaker tanpa komputer' },
    aloneSub: 'Speaker akan mengunduh versi baru sendiri',
    aloneTitle: { mac: 'Perbarui speaker tanpa Mac?', computer: 'Perbarui speaker tanpa komputer?' },
    aloneText: {
        mac: 'Biasanya Mac yang memberikan versi baru ke speaker. Tanpa Mac, speaker mengunduh sendiri versi itu, memeriksa tanda tangan digitalnya, dan mencobanya. Jika versi baru tidak bisa berjalan, speaker kembali ke versi sebelumnya. Setelah Mac online, perbarui juga DuoWave di sana.',
        computer: 'Biasanya komputer yang memberikan versi baru ke speaker. Tanpa komputer, speaker mengunduh sendiri versi itu, memeriksa tanda tangan digitalnya, dan mencobanya. Jika versi baru tidak bisa berjalan, speaker kembali ke versi sebelumnya. Setelah komputer online, perbarui juga DuoWave di sana.',
    },

    // The strip over a place
    strip: 'Versi baru DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Detail',
    hide: 'Sembunyikan sampai versi berikutnya',
};

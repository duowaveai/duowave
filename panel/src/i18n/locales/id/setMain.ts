// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const id: PartialTranslation<typeof ru> = {
    attention: 'Layak dilihat',
    hearing: 'Pendengaran',
    whereHere: 'di sini',
    whereHelper: 'pembantu',
    whereCloud: 'cloud',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Suara',
    and: 'dan',
    // The state on the right
    works: 'berfungsi',
    broken: 'tidak berfungsi',
    notChosen: 'belum dipilih',
    limit: 'batas',
    look: 'perlu dilihat',
    preparing: (percent: number | null) => (percent === null ? 'sedang menyiapkan' : `sedang menyiapkan, ${percent}%`),
    off: 'mati',
    starting: 'sedang menyala',
    downloading: (percent: number | null) => (percent === null ? 'sedang mengunduh' : `sedang mengunduh, ${percent}%`),
    stopping: 'sedang berhenti',
    failed: 'gagal',
    paused: 'menunggu “Coba lagi”',
    notHere: 'bukan di komputer ini',
    // Hearing
    hearHere: 'Mengenali suara di komputer ini',
    hearHereStation: 'Speaker sendiri yang mengenali suara',
    hearBy: (name: string) => `“${name}” yang mengenali suara`,
    hearCloud: (name: string) => (name ? `Suara dikenali di cloud, ${name}` : 'Suara dikenali di cloud'),
    hearYandex: 'Cloud speaker yang mengenali suara',
    hearNone: 'Belum ada yang mengenali suara',
    // Model
    whereHearing: 'Di mana suara dikenali',
    whereVoice: 'Di mana suara terdengar',
    whereModel: 'Di mana model berpikir',
    whereAbout: 'Perangkat yang dipilih bekerja selama terhubung. Jika tidak, rumah memakai yang berikutnya sesuai urutan.',
    whereHome: 'Sesuai keputusan rumah',
    whereHomeSub: 'Sesuai urutan Turbo di “Perangkat”',
    whereNow: 'Bekerja sekarang',
    whereAway: 'Tidak terhubung',
    modelAuto: (provider: string) => `${provider}, DuoWave memilih sendiri model cepat dan pintar`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, cepat ${fast}, pintar ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Cepat di ${fastProvider}, pintar di ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Dari pengaturan peluncuran: ${title}, ${model}`,
    modelNone: 'Model belum dipilih',
    // Voice
    speakHere: 'Menjawab dengan suara di komputer ini',
    speakHereStation: 'Speaker sendiri yang menjawab dengan suara',
    speakBy: (name: string) => `“${name}” menjawab dengan suara`,
    speakCloud: (name: string) => (name ? `Suara datang dari cloud, ${name}` : 'Suara datang dari cloud'),
    speakAlice: 'Menjawab dengan suara speaker',
    speakNone: 'Belum ada yang menjawab dengan suara',
    // Agent
    agentBox: 'Di mesin Linux sendiri di komputer ini',
    agentElsewhere: 'Belum ada agen bawaan untuk komputer ini. Anda bisa menghubungkan agen Anda sendiri di halaman “Agen”.',
    // Connections
    connectedNone: 'Belum ada yang terhubung',
    connectedMore: (names: string, more: number) => `${names} dan ${more} lainnya`,
    connectedCount: (n: number) => `${n} terhubung`,
    connectedZero: 'tidak ada',
    // Devices
    count: (n: number) => (['satu', 'dua', 'tiga', 'empat'][n - 1] ?? String(n)),
    hears: 'mendengar',
    thinks: 'berpikir',
    speaks: 'berbicara',
    thisComputer: 'Komputer ini',
    offline: (n: number) => `tidak terhubung: ${n}`,
    // This computer
    launchAtLogin: 'Mulai saat masuk',
    launchAtLoginSub: 'DuoWave mulai bersama komputer dan bekerja di latar belakang.',
    keepAwake: 'Jaga komputer tetap terjaga',
    keepAwakeSub: 'Agen menyelesaikan pekerjaan selagi Anda tidak ada. Layar bisa tetap gelap.',
};

export default id;

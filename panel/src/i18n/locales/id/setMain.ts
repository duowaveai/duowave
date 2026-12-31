// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const id: PartialTranslation<typeof ru> = {
    attention: 'Layak dilihat',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'tidak berfungsi',
    notChosen: 'belum dipilih',
    limit: 'batas',
    look: 'perlu dilihat',
    preparing: (percent: number | null) => (percent === null ? 'sedang menyiapkan' : `sedang menyiapkan, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Di mana suara dikenali',
    whereVoice: 'Di mana suara terdengar',
    whereModel: 'Di mana model berpikir',
    whereAbout: 'Perangkat yang dipilih bekerja selama terhubung. Jika tidak, rumah memakai yang berikutnya sesuai urutan.',
    whereHome: 'Sesuai keputusan rumah',
    whereHomeSub: 'Sesuai urutan Turbo di “Perangkat”',
    whereNow: 'Bekerja sekarang',
    whereAway: 'Tidak terhubung',
    // Voice
    // Agent
    // Connections
    nobody: 'Tidak ada',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave yang memilih model',
    modelPair: (fast: string, smart: string) => `Cepat ${fast}, pintar ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Belum ada yang terhubung',
    connectedMore: (names: string, more: number) => `${names} dan ${more} lainnya`,
    // Devices
    // This computer
    launchAtLogin: 'Mulai saat masuk',
    launchAtLoginSub: 'DuoWave mulai bersama komputer dan bekerja di latar belakang.',
    launchAtLoginSub__mac: 'DuoWave mulai bersama Mac dan bekerja di latar belakang.',
    keepAwake: 'Jaga komputer tetap terjaga',
    keepAwake__mac: 'Jaga Mac tetap terjaga',
    keepAwakeSub: 'Agen menyelesaikan pekerjaan selagi Anda tidak ada. Layar bisa tetap gelap.',
};

export default id;

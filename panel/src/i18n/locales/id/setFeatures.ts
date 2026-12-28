// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
// (screens/set/features.tsx, screens/dictation.tsx, meetings.tsx, touch.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Bicara, dan teks muncul di posisi kursor.',
    meetings: 'Merekam panggilan dan menulis apa yang disepakati.',
    touch: 'Mengeklik dan mengetik di layar sesuai ucapan Anda.',
    recordings: (n: number): string => (n > 0 ? `Rekaman: ${n}` : 'Belum ada rekaman'),
    needsAccess: 'Perlu izin',
    unfit: 'Bukan untuk komputer ini',
    apps: 'Aplikasi dengan pengaturan sendiri',

    // What a feature hears with
    auto: 'Otomatis',
    thisComputer: 'Di komputer ini',
    openPage: (page: string) => `Buka “${page}”`,

    // Dictation
    moreDictation: 'Bahasa, pengenalan, mikrofon, bunyi, input teks',
    hearing: 'Pendengaran',
    sound: 'Bunyi',
    input: 'Input teks',

    // Meeting notes
    moreMeetings: 'Suara komputer, bahasa, mikrofon, jenis catatan',
    recent: 'Terbaru',
    all: (n: number) => `Semua ${n}`,
    fewer: 'Tampilkan lebih sedikit',
    transcriptAndNotes: 'Transkrip dan catatan',

    // ScreenWave
    moreTouch: 'Siapa yang boleh memanggil, ponsel, catatan untuk aplikasi',
    touchKey: 'Tekan dan katakan apa yang harus dilakukan.',
    change: 'Ubah',
    choose: 'Pilih',
    works: 'Cara kerjanya',
    touchHearing: 'Pendengaran',
    touchHearingSub: 'Perintah didengar dengan pendengaran yang sama seperti dalam percakapan.',
    touchVoice: 'Suara jawaban',
    touchVoiceSub: 'Sama dengan suara Deevi saat menjawab.',
};

export default words;

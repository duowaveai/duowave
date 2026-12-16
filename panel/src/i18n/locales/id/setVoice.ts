// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const id: PartialTranslation<typeof ru> = {
    hearing: 'Pendengaran',
    voice: 'Suara',
    whereHear: 'Tempat mengenali',
    whereHearLabel: 'Tempat mengenali ucapan',
    whereSpeak: 'Tempat mengucapkan',
    whereSpeakLabel: 'Tempat mengucapkan jawaban',
    sideHere: 'Di komputer',
    sideCloud: 'Di cloud',
    bridge: 'Mendengar lewat internet selama diunduh',
    cloudService: 'Layanan di cloud',
    modelServing: 'Sedang mendengar',
    modelBetter: 'Lebih akurat untuk bahasa Anda',
    modelFirst: 'Yang pertama untuk bahasa Anda',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'terunduh',
    choose: 'Pilih',
    download: 'Unduh',
    chooseModel: (title: string) => `Pilih ${title}`,
    downloadModel: (title: string) => `Unduh ${title}`,
    languageNeeds: (language: string) => `Bahasa "${language}" butuh model lain`,
    languageNeedsSub: 'Diunduh sekali lalu mulai sendiri',
    allHearing: 'Semua model pendengaran',
    hearingModels: 'Model pendengaran',
    where: 'Tempat bekerja',
    whereCloud: 'Di cloud',
    whereYandex: 'Cloud speaker',
    whereNone: 'Belum di mana pun',
    answerVoice: 'Suara jawaban',
    change: 'Ubah',
    noVoice: 'Tidak ada suara',
    aliceVoice: 'Speaker',
    cloudVoice: 'Suara cloud',
    computerVoice: 'Suara komputer',
    reading: 'Membaca apa yang didengar dan diucapkan sekarang',
    samplePhrase: 'Halo! Begini bunyi suara yang saya pakai untuk menjawab.',
};

export default id;

// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const id: PartialTranslation<typeof ru> = {
    title: 'Ucapkan',
    stationOnline: 'speaker daring',
    stationOffline: 'speaker luring',
    placeholder: 'Apa yang mau diucapkan?',
    inputLabel: 'Teks untuk diucapkan',
    sendLabel: 'Ucapkan',
    said: 'Speaker sudah mengucapkannya.',
    noAnswer: 'Speaker tidak merespons. Mungkin sedang sibuk, coba lagi.',
    noSession: 'Tidak ada sesi aktif dengan speaker.',
    failed: 'Gagal. Coba lagi.',
    voiceLabel: 'Dengan suara siapa',
    voiceOwn: 'Suara karakter',
    voiceAlice: 'Speaker',
    onStation: 'Diputar di speaker.',
    onComputer: 'Diputar di komputer ini.',
    onComputer__mac: 'Diputar di Mac ini.',
    saying: 'Mengucapkan…',
    saidHere: 'Sudah diucapkan.',
    noOwnVoiceHere: 'Komputer ini tidak punya suara sendiri. Pilih suara di “Pengaturan” → “Deevi”.',
    noOwnVoiceHere__mac: 'Mac ini tidak punya suara sendiri. Pilih suara di “Pengaturan” → “Deevi”.',
    rowTitle: 'Ucapkan teks',
    rowSub: 'DuoWave mengucapkan apa yang Anda tulis',
};

export default id;

// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const id: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Punya kode undangan?',
    dwInviteLabel: 'Kode undangan',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Terapkan',
    dwInviteWhy: 'Masukkan sebelum masuk: hadiah undangan hanya diberikan saat Anda pertama kali masuk di situs.',
    dwNoCode: 'Hubungkan tanpa kode',

    keyUnknown: 'Saya tidak mengenali layanan dari kunci ini. Tambahkan di “Pengaturan” → “Berpikir”, di sana Anda bisa memilih layanannya sendiri.',
    keyUnknownNote: 'Saya tidak mengenali layanan dari kunci ini. Masukkan alamatnya — apa pun yang kompatibel dengan OpenAI bisa dipakai.',
    keyUrlLabel: 'Alamat layanan',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Model',
    keyModelPlaceholder: 'Model — jika layanannya tidak menyebutkan sendiri',
    keyNeedsUrl: 'Masukkan alamat layanan: diawali https://.',

    localAgain: 'Periksa lagi',
    localFoundNote: (model: string) => `${model} menjawab, dan pertanyaan tidak pernah meninggalkan rumah. Kami memilihnya untuk Anda; untuk mengganti, buka “Pengaturan” → “Berpikir”.`,
    localFoundBackup: (model: string, title: string) =>
        `${model} menjawab. Saat model di komputer ini diam, pertanyaan dikirim ke cadangan, “${title}”, lewat internet. Untuk mengganti, buka “Pengaturan” → “Berpikir”.`,
    localFoundSmart: (model: string, title: string) =>
        `${model} menjawab; pertanyaan sulit dikirim ke “${title}” lewat internet. Untuk mengganti, buka “Pengaturan” → “Berpikir”.`,
    noBackup: 'Tanpa cadangan',

    step: {
        waitTitle: (name: string) => `Menunggu Anda di halaman ${name}`,
        waitNote: 'Kami membukanya di peramban. Masuk lalu tekan “Izinkan”. Semua di sini terjadi sendiri.',
        openAgain: 'Buka lagi',
        manual: 'Tidak kembali sendiri?',
        inviteSet: 'Kode undangan sudah terisi. Hadiah datang bersama saat Anda masuk.',
        thinks: (model: string) => `${model} berpikir`,
        connect: 'Hubungkan',
        hearingList: 'Yang mendengar',
        hearCloud: 'Lewat internet',
        keyOfService: (names: string) => (names ? `Perlu kunci layanan: ${names}.` : 'Perlu kunci layanan.'),
        serviceKey: 'Kunci layanan',
        keyUnknown: 'Dari kunci ini tidak terlihat milik layanan apa. Hubungkan layanannya di pengaturan, di halaman “Percakapan”.',
        voiceList: 'Suara yang menjawab',
        voiceDownload: 'diunduh saat dipilih',
        voicesMore: 'Suara lain dan suara Anda sendiri ada di pengaturan.',
        voiceDuowaveHead: 'DuoWave dengan langganan',
        voiceCloudHead: 'Dari internet',
        voiceBy: (service: string) => `${service}, lewat internet`,
        voiceCloud: 'Suara dari internet',
    },
};

export default id;

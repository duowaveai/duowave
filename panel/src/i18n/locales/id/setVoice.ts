// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const id: PartialTranslation<typeof ru> = {
    hearing: 'Pendengaran',
    duowaveHears: 'Di cloud, DuoWave yang mendengar dengan langganan Anda. Suara ucapan Anda akan dikirim ke cloud DuoWave.',
    bridge: 'Mendengar lewat internet selama diunduh',
    choose: 'Pilih',
    downloadModel: (title: string) => `Unduh ${title}`,
    languageNeeds: (language: string) => `Bahasa "${language}" butuh model lain`,
    languageNeedsSub: 'Diunduh sekali lalu mulai sendiri',
    change: 'Ubah',
    aliceVoice: 'Speaker',
    samplePhrase: 'Halo! Begini bunyi suara yang saya pakai untuk menjawab.',
};

export default id;

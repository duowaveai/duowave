// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const id: PartialTranslation<typeof ru> = {
    hearingTitle: 'Pendengaran awan',
    voiceTitle: 'Suara awan',
    hearingWindow: 'Pendengaran di awan',
    voiceWindow: 'Suara di awan',
    hearingAbout: 'Layanan di internet mengenali ucapan, tanpa model di komputer dan tanpa awan si speaker. Setiap frasa dikirim ke sana sebagai permintaan tersendiri.',
    voiceAbout: 'Layanan di internet mengucapkan jawabannya, tanpa model di komputer dan tanpa awan si speaker.',
    service: 'Layanan',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Alamat sendiri',
    off: 'Nonaktif',
    model: 'Model',
    voice: 'Suara',
    url: 'Alamat layanan',
    urlHint: 'https://… /v1, kompatibel OpenAI',
    keyOf: (service: string) => `Kunci ${service}`,
    keyShared: (service: string) => `Kunci ${service} sudah ada: sama dengan kunci milik model.`,
    keySharedNote: 'Kunci ini dipakai bersama model: kunci baru juga menggantikannya di sana.',
    keyOwn: 'Kunci tersimpan.',
    keyOptional: 'Kunci, jika layanan memintanya',
    newKey: 'Kunci baru',
    save: 'Simpan',
    check: 'Periksa',
    works: 'Berfungsi.',
    ready: 'berfungsi',
    notReady: 'belum diatur',
    fromEnv: 'Diatur di .env DuoWave. Simpan di sini untuk mengaturnya dari panel.',
    keyKept: 'Kunci disimpan di brankas DuoWave.',
    adminOnly: 'Hanya administrator yang bisa mengaturnya.',
    whereKey: 'Cara mendapatkan kunci',
    saved: 'Tersimpan. Berfungsi mulai frasa berikutnya.',
};

export default id;

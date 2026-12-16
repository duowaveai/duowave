// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const tr: PartialTranslation<typeof ru> = {
    hearingTitle: 'Bulut dinleme',
    voiceTitle: 'Bulut ses',
    hearingWindow: 'Bulutta dinleme',
    voiceWindow: 'Bulutta ses',
    hearingAbout: 'İnternetteki bir hizmet konuşmayı tanır; bilgisayarın modelleri ve Hoparlörün bulutu olmadan. Her cümle oraya ayrı bir istek olarak gider.',
    voiceAbout: 'İnternetteki bir hizmet yanıtları seslendirir; bilgisayarın modelleri ve Hoparlörün bulutu olmadan.',
    service: 'Hizmet',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Kendi adres',
    off: 'Kapalı',
    model: 'Model',
    voice: 'Ses',
    url: 'Hizmet adresi',
    urlHint: 'https://… /v1, OpenAI uyumlu',
    keyOf: (service: string) => `${service} anahtarı`,
    keyShared: (service: string) => `${service} anahtarı zaten burada: modelinkiyle aynı.`,
    keySharedNote: 'Bu anahtar modelle ortaktır: yenisi onu orada da değiştirir.',
    keyOwn: 'Anahtar kaydedildi.',
    keyOptional: 'Anahtar, hizmet istiyorsa',
    newKey: 'Yeni anahtar',
    save: 'Kaydet',
    check: 'Denetle',
    works: 'Çalışıyor.',
    ready: 'çalışıyor',
    notReady: 'ayarlanmadı',
    fromEnv: 'DuoWave’in .env dosyasında ayarlı. Panelden yönetmek için buraya kaydedin.',
    keyKept: 'Anahtar DuoWave’in kasasında saklanır.',
    adminOnly: 'Yalnızca bir yönetici ayarlayabilir.',
    whereKey: 'Anahtar nereden alınır',
    saved: 'Kaydedildi. Sonraki cümleden itibaren çalışır.',
};

export default tr;

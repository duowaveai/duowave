// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const tr: PartialTranslation<typeof ru> = {
    title: 'Söyle',
    stationOnline: 'Hoparlör çevrimiçi',
    stationOffline: 'Hoparlör çevrimdışı',
    placeholder: 'Ne söylesin?',
    inputLabel: 'Söylenecek metin',
    sendLabel: 'Söyle',
    said: 'Hoparlör söyledi.',
    noAnswer: 'Hoparlör yanıt vermedi. Şu anda meşgul olabilir, tekrar deneyin.',
    noSession: 'Hoparlörle canlı oturum yok.',
    failed: 'Olmadı. Tekrar deneyin.',
    voiceLabel: 'Kimin sesiyle',
    voiceOwn: 'Karakterin sesi',
    voiceAlice: 'Hoparlör',
    onStation: 'Hoparlörde çalacak.',
    onComputer: 'Bu bilgisayarda çalacak.',
    onComputer__mac: 'Bu Mac’te çalacak.',
    saying: 'Söylüyor…',
    saidHere: 'Söylendi.',
    noOwnVoiceHere: 'Bu bilgisayarın kendi sesi yok. “Ayarlar” → “Deevi” bölümünde bir ses seçin.',
    noOwnVoiceHere__mac: 'Bu Mac’in kendi sesi yok. “Ayarlar” → “Deevi” bölümünde bir ses seçin.',
    rowTitle: 'Metin söyle',
    rowSub: 'DuoWave yazdığınızı söyler',
};

export default tr;

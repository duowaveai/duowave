// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const words: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'dizüstü',
        weak: 'modeller için kendi başına zayıf',
    },
    speaker: {
        alice: 'Alisa',
        callNote: 'Hoparlördeki her kelime 8–14 MB RAM alır.',
    },
    mind: {
        why: {
            parakeet: '25 Avrupa dilini anlar ve bu bilgisayarda hızlı çalışır',
            parakeet__mac: '25 Avrupa dilini anlar ve bu Mac’te hızlı çalışır',
            whisperTurbo: 'neredeyse her dili anlar ve bu bilgisayarda iyi çalışır',
            whisperTurbo__mac: 'neredeyse her dili anlar ve bu Mac’te iyi çalışır',
            gigaam: 'Rusçayı en iyi anlar ve RAM\'i korur',
            whisperSmall: 'hafif: zayıf bilgisayarı yormaz',
            whisperSmall__mac: 'hafif: zayıf Mac’i yormaz',
            piper: 'doğal seslenir ve işlemcide çalışır',
            alba: 'bu dilin henüz kendi sesi yok, İngilizce biri konuşuyor',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${total} MB içinden ${done}`,
    },
    more: {
        phoneTitle: 'Telefon',
        phoneLead: 'Panel ve konuşma telefondan. Kamerayı koda doğrultun.',
        phoneQr: 'Kodu göster',
        phoneNext: 'Telefon için kod',
        speakerTitle: 'Hoparlör',
        speakerLead: 'Bir Yandex Station odada duyar ve cevap verir.',
        speakerMac: 'Mac yerel ağ izni isteyecek: DuoWave hoparlörü böyle bulur.',
        speakerRoot: 'Hoparlörde root ve SSH olmalı.',
        speakerGuide: 'Root nasıl alınır',
        speakerOpen: 'Hoparlör bul',
        speakerNext: 'Hoparlör araması',
        speakerDone: 'Bağlandı',
        turboLead: 'Bir mini PC, Mac mini ya da başka bir bilgisayar ağır işleri üstlenir: konuşma, modeller ve ajanlar.',
        turboOpen: 'Bir Turbo ekle',
        turboWait: '6 haneli kodu burada görünecek. Bilgisayarın istemesi bekleniyor.',
        turboJoined: (name: string) => (name ? `«${name}» bağlandı` : 'Turbo bağlandı'),
        turboNext: 'İkinci bilgisayar',
        wordDownloads: (size: string) => `${size} indirir`,
        deviceTitle: 'Bir DuoWave cihazı',
        deviceLead: 'Ekranlı yuvarlak bir anahtarlık: üzerinde Deevi yaşar, dinler ve cevap verir. Bir de saatler, kulaklıklar ve mikrofonu olan her şey.',
        soon: 'Yakında',
        again: 'Aç',
        done: 'Bitti',
    },
    done: {
        dictationOff: 'kapalı',
        notChosen: 'seçilmedi',
    },
};

export default words;

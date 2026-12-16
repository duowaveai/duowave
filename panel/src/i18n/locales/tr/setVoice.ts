// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const tr: PartialTranslation<typeof ru> = {
    hearing: 'Duyma',
    voice: 'Ses',
    whereHear: 'Nerede tanınsın',
    whereHearLabel: 'Konuşma nerede tanınsın',
    whereSpeak: 'Nerede seslendirilsin',
    whereSpeakLabel: 'Cevaplar nerede seslendirilsin',
    sideHere: 'Bilgisayarda',
    sideCloud: 'Bulutta',
    bridge: 'İndirilirken internet üzerinden dinle',
    cloudService: 'Buluttaki hizmet',
    modelServing: 'Şu an dinliyor',
    modelBetter: 'Diliniz için daha doğru',
    modelFirst: 'Diliniz için ilk olan',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'indirildi',
    choose: 'Seç',
    download: 'İndir',
    chooseModel: (title: string) => `${title} modelini seç`,
    downloadModel: (title: string) => `${title} modelini indir`,
    languageNeeds: (language: string) => `“${language}” dili için başka bir Model gerekli`,
    languageNeedsSub: 'Bir kez indirilir ve kendi başına başlar',
    allHearing: 'Tüm duyma Modelleri',
    hearingModels: 'Duyma Modelleri',
    where: 'Nerede çalışır',
    whereCloud: 'Bulutta',
    whereYandex: 'Hoparlörün bulutu',
    whereNone: 'Henüz hiçbir yerde',
    answerVoice: 'Cevap sesi',
    change: 'Değiştir',
    noVoice: 'Ses yok',
    aliceVoice: 'Hoparlör',
    cloudVoice: 'Bulut sesi',
    computerVoice: 'Bilgisayar sesi',
    reading: 'Şu an ne duyduğunu ve söylediğini okuyorum',
    samplePhrase: 'Merhaba! Cevap verirken kullandığım ses böyle duyuluyor.',
};

export default tr;

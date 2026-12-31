// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const tr: PartialTranslation<typeof ru> = {
    hearing: 'Duyma',
    duowaveHears: 'Bulutta, aboneliğinizle DuoWave duyar. Cümlelerinizin sesi DuoWave bulutuna gidecek.',
    bridge: 'İndirilirken internet üzerinden dinle',
    choose: 'Seç',
    downloadModel: (title: string) => `${title} modelini indir`,
    languageNeeds: (language: string) => `“${language}” dili için başka bir Model gerekli`,
    languageNeedsSub: 'Bir kez indirilir ve kendi başına başlar',
    change: 'Değiştir',
    aliceVoice: 'Hoparlör',
    samplePhrase: 'Merhaba! Cevap verirken kullandığım ses böyle duyuluyor.',
};

export default tr;

// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const tl: PartialTranslation<typeof ru> = {
    hearing: 'Pandinig',
    duowaveHears: 'Sa cloud, DuoWave ang nakikinig, sa subscription mo. Mapupunta sa cloud ng DuoWave ang tunog ng mga sinasabi mo.',
    bridge: 'Makinig through internet habang nagda-download',
    choose: 'Piliin',
    downloadModel: (title: string) => `I-download ang ${title}`,
    languageNeeds: (language: string) => `Kailangan ng ibang Model ang wika na “${language}”`,
    languageNeedsSub: 'Isang beses lang itong magda-download, at magiging okay na mag-isa',
    change: 'Palitan',
    aliceVoice: 'Speaker',
    samplePhrase: 'Kumusta! Ganito ang tunog ng boses na ginagamit ko sa pagsagot.',
};

export default tl;

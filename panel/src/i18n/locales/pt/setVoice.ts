// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const pt: PartialTranslation<typeof ru> = {
    hearing: 'Audição',
    duowaveHears: 'Na nuvem, quem escuta é o DuoWave, com a sua assinatura. O som das suas frases vai para a nuvem do DuoWave.',
    bridge: 'Ouvir pela internet enquanto baixa',
    choose: 'Escolher',
    downloadModel: (title: string) => `Baixar ${title}`,
    languageNeeds: (language: string) => `O idioma “${language}” precisa de outro modelo`,
    languageNeedsSub: 'Baixa uma vez e começa sozinho',
    change: 'Alterar',
    aliceVoice: 'Alto-falante',
    samplePhrase: 'Olá! É assim que soa a voz com que eu respondo.',
};

export default pt;

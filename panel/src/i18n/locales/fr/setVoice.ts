// French: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const fr: PartialTranslation<typeof ru> = {
    hearing: 'Ouïe',
    duowaveHears: 'Dans le cloud, c’est DuoWave qui écoute, avec votre abonnement. Le son de vos phrases ira dans le cloud de DuoWave.',
    bridge: 'Écouter par internet pendant le téléchargement',
    choose: 'Choisir',
    downloadModel: (title: string) => `Télécharger ${title}`,
    languageNeeds: (language: string) => `La langue « ${language} » a besoin d’un autre modèle`,
    languageNeedsSub: 'Il se télécharge une fois et démarre tout seul',
    change: 'Modifier',
    aliceVoice: 'Enceinte',
    samplePhrase: 'Bonjour ! Voici à quoi ressemble la voix avec laquelle je réponds.',
};

export default fr;

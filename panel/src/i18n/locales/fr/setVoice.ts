// French: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const fr: PartialTranslation<typeof ru> = {
    hearing: 'Ouïe',
    voice: 'Voix',
    bridge: 'Écouter par internet pendant le téléchargement',
    modelServing: 'Écoute en ce moment',
    modelBetter: 'Plus précis pour votre langue',
    modelFirst: 'Le premier pour votre langue',
    modelSub: (note: string, mb: number) => `${note}, ${mb} Mo`,
    choose: 'Choisir',
    download: 'Télécharger',
    downloadModel: (title: string) => `Télécharger ${title}`,
    languageNeeds: (language: string) => `La langue « ${language} » a besoin d’un autre modèle`,
    languageNeedsSub: 'Il se télécharge une fois et démarre tout seul',
    allHearing: 'Tous les modèles d’écoute',
    hearingModels: 'Modèles d’écoute',
    where: 'Où il fonctionne',
    whereCloud: 'Dans le cloud',
    whereYandex: 'L’enceinte avec Yandex',
    whereNone: 'Nulle part pour l’instant',
    change: 'Modifier',
    noVoice: 'Aucune voix',
    aliceVoice: 'Enceinte',
    cloudVoice: 'Voix du cloud',
    computerVoice: 'Voix de l’ordinateur',
    reading: 'Lecture de ce qu’il entend et dit en ce moment',
    samplePhrase: 'Bonjour ! Voici à quoi ressemble la voix avec laquelle je réponds.',
};

export default fr;

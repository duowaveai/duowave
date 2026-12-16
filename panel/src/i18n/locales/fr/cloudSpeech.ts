// French: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const fr: PartialTranslation<typeof ru> = {
    hearingTitle: 'Ouïe dans le cloud',
    voiceTitle: 'Voix dans le cloud',
    hearingWindow: 'Ouïe dans le cloud',
    voiceWindow: 'Voix dans le cloud',
    hearingAbout: 'Un service sur internet reconnaît la parole, sans les modèles de l’ordinateur et sans le cloud de l’enceinte. Chaque phrase part là-bas comme une requête à part.',
    voiceAbout: 'Un service sur internet donne une voix aux réponses, sans les modèles de l’ordinateur et sans le cloud de l’enceinte.',
    service: 'Service',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Adresse personnelle',
    off: 'Désactivé',
    model: 'Modèle',
    voice: 'Voix',
    url: 'Adresse du service',
    urlHint: 'https://… /v1, compatible OpenAI',
    keyOf: (service: string) => `Clé ${service}`,
    keyShared: (service: string) => `La clé ${service} est déjà là : la même que celle du modèle.`,
    keySharedNote: 'Cette clé est partagée avec le modèle : une nouvelle la remplacera aussi là-bas.',
    keyOwn: 'La clé est enregistrée.',
    keyOptional: 'Clé, si le service en demande une',
    newKey: 'Nouvelle clé',
    save: 'Enregistrer',
    check: 'Vérifier',
    works: 'Ça fonctionne.',
    ready: 'fonctionne',
    notReady: 'non configuré',
    fromEnv: 'Défini dans le .env de DuoWave. Enregistrez-la ici pour la gérer depuis le tableau de bord.',
    keyKept: 'La clé est gardée dans le coffre de DuoWave.',
    adminOnly: 'Seul un administrateur peut la configurer.',
    whereKey: 'Où trouver une clé',
    saved: 'Enregistré. Ça fonctionne dès la phrase suivante.',
};

export default fr;

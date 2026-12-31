// French: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Parlez, et le texte va là où est le curseur.',
    meetings: 'Enregistre un appel et note ce qui a été convenu.',
    touch: 'Clique et tape sur l’écran selon vos mots.',
    needsAccess: 'Autorisation requise',
    unfit: 'Pas pour cet ordinateur',
    unfit__mac: 'Pas pour ce Mac',
    recordings: (n: number): string => (n > 0 ? `Enregistrements : ${n}` : 'Aucun enregistrement pour l’instant'),

    // What a feature hears with
    auto: 'Automatique',
    thisComputer: 'Sur cet ordinateur',
    thisComputer__mac: 'Sur ce Mac',
    openPage: (page: string) => `Ouvrir « ${page} »`,

    // Dictation
    moreDictation: 'Langue, reconnaissance, microphone, sons, saisie du texte',
    hearing: 'Écoute',
    sound: 'Son',
    input: 'Saisie',

    // Meeting notes
    moreMeetings: 'Son de l’ordinateur, langue, microphone, type de notes',
    moreMeetings__mac: 'Son du Mac, langue, microphone, type de notes',
    recent: 'Récents',
    all: (n: number) => `Tout voir : ${n}`,
    fewer: 'Voir moins',
    transcriptAndNotes: 'Transcription et notes',

    // ScreenWave
    moreTouch: 'Qui peut l’appeler, téléphones, notes pour les applications',
    touchKey: 'Appuyez et dites ce qu’il faut faire.',
    change: 'Modifier',
    choose: 'Choisir',
    works: 'Comment ça marche',
    touchHearing: 'Écoute',
    touchHearingSub: 'Les commandes sont entendues par ce qui vous entend dans une conversation.',
    touchVoice: 'Voix des réponses',
    touchVoiceSub: 'La même que celle de Deevi.',
};

export default words;

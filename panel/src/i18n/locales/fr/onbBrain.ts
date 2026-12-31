// French: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const fr: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'Vous avez un code d’invitation ?',
    dwInviteLabel: 'Code d’invitation',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Appliquer',
    dwInviteWhy: 'Saisissez-le avant de vous connecter : le cadeau d’invitation n’est donné qu’à votre toute première connexion sur le site.',
    dwNoCode: 'Connecter sans code',

    keyUnknown: 'Je ne reconnais pas le service de cette clé. Ajoutez-la dans « Paramètres » → « Réflexion », où vous pouvez choisir le service vous-même.',
    keyUnknownNote: 'Je ne reconnais pas le service de cette clé. Saisissez son adresse — toute adresse compatible OpenAI convient.',
    keyUrlLabel: 'Adresse du service',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Modèle',
    keyModelPlaceholder: 'Modèle — si le service ne le nomme pas lui-même',
    keyNeedsUrl: 'Saisissez l’adresse du service : elle commence par https://.',

    localAgain: 'Vérifier encore',
    localFoundNote: (model: string) => `${model} répond, et les questions ne quittent jamais la maison. Nous l’avons choisi pour vous ; pour le changer, allez dans « Paramètres » → « Réflexion ».`,
    localFoundBackup: (model: string, title: string) =>
        `${model} répond. Quand le modèle de cet ordinateur reste silencieux, la question part vers le secours, « ${title} », par internet. Pour changer, allez dans « Paramètres » → « Réflexion ».`,
    localFoundSmart: (model: string, title: string) =>
        `${model} répond ; les questions difficiles partent vers « ${title} » par internet. Pour changer, allez dans « Paramètres » → « Réflexion ».`,
    noBackup: 'Pas de secours',

    step: {
        waitTitle: (name: string) => `Nous vous attendons sur la page ${name}`,
        waitNote: 'Nous l’avons ouverte dans le navigateur. Connectez-vous et appuyez sur « Autoriser ». Ici, tout se fait tout seul.',
        openAgain: 'Rouvrir',
        manual: 'Pas de retour tout seul ?',
        inviteSet: 'Le code d’invitation est saisi. Le cadeau arrive avec la connexion.',
        thinks: (model: string) => `${model} réfléchit`,
        connect: 'Connecter',
        hearingList: 'Ce qui écoute',
        hearCloud: 'Par internet',
        keyOfService: (names: string) => (names ? `Il faut la clé d’un service : ${names}.` : 'Il faut la clé d’un service.'),
        serviceKey: 'La clé du service',
        keyUnknown: 'Cette clé ne dit pas à quel service elle appartient. Connectez le service dans les paramètres, sur la page « Conversation ».',
        voiceList: 'Quelle voix répond',
        voiceDownload: 'se télécharge une fois choisie',
        voicesMore: 'D’autres voix et votre propre voix sont dans les paramètres.',
        voiceDuowaveHead: 'DuoWave par abonnement',
        voiceCloudHead: 'Par internet',
        voiceBy: (service: string) => `${service}, par internet`,
        voiceCloud: 'Une voix d’internet',
    },
};

export default fr;

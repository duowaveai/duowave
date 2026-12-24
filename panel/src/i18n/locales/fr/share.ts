// French: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const fr: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'les liens d’une application sont autorisés par l’administrateur',
    cannotAsk: 'le tableau de bord ne peut pas demander',
    badSender: 'de : personne ou app/<id>',
    cannotShare: 'le tableau de bord ne peut pas afficher « Partager »',
    fileNotHouse: 'le fichier doit être une adresse dans les dossiers de la maison : files/…',
    nothingToSend: 'rien à envoyer : il faut une adresse ou un texte',
    cannotRecord: 'le tableau de bord ne peut pas enregistrer',
    folderNotHouse: 'le dossier doit être une adresse dans les dossiers de la maison : files/…',
    recordCancelled: 'enregistrement annulé',
    recordBusy: 'un enregistrement est déjà en cours',
    draftNoShare: 'un brouillon n’envoie rien',
    draftNoFolder: 'un brouillon n’a pas de dossier propre',
    draftSettings: 'les paramètres d’un brouillon se changent dans l’atelier',
    settingsAdminOnly: 'les paramètres d’une application sont changés par l’administrateur',
    title: 'Partager',
    textOnly: 'texte',
    fileNotReady: (why: string) => `Le fichier n’est pas prêt : ${why}`,
    menuFailed: (why: string) => `Le menu ne s’est pas ouvert : ${why}`,
    savedToVideos: (name: string) => `Enregistré dans « Vidéos » : ${name}`,
    downloaded: 'Téléchargé',
    textCopied: 'Texte copié',
    copyRefused: 'Le navigateur n’a pas laissé copier. Sélectionnez le texte et copiez-le vous-même.',
    pageOpened: (title: string, fromApp: boolean) =>
        `La page « ${title} » s’est ouverte dans un nouvel onglet : choisissez-y le fichier ${fromApp ? 'dans « Vidéos » ou les téléchargements' : 'dans votre dossier'}.`,
    sent: (title: string) => `Envoyé : ${title}`,
    done: 'Terminé',
    sendMenu: 'Envoyer…',
    saveToVideos: 'Enregistrer dans « Vidéos »',
    download: 'Télécharger',
    copyText: 'Copier le texte',
    sending: 'Envoi…',
    gatewaySendsTitle: 'DuoWave envoie',
    pagesTitle: 'Plateformes, chargez le fichier vous-même',
    send: 'Envoyer',
    openPage: 'Ouvrir',
    recordTitle: 'Enregistrer avec votre propre voix',
    upTo: (seconds: number) => `jusqu’à ${seconds} s`,
    saving: 'Enregistrement…',
    record: 'Enregistrer',
    stop: (seconds: number) => `Stop · ${seconds} s`,
    cancel: 'Annuler',
    micToApp: 'C’est le tableau de bord qui ouvre le micro, la fenêtre de l’application ne l’a jamais. L’enregistrement va dans le dossier de l’application.',
    intoFolder: (name: string) => `L’enregistrement va dans « ${name} ».`,
    asks: (title: string) => `« ${title} » demande`,
    once: 'Répondez une seule fois, puis plus de questions. Vous pourrez changer cela dans les « Liens » de l’application.',
    allowAll: 'Tout autoriser',
    notNow: 'Pas maintenant',
    leavesHouseShort: 'quitte la maison',
};

export default fr;

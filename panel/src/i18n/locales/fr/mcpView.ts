// French: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const fr: PartialTranslation<typeof ru> = {
    closed: 'Fenêtre fermée',
    stopped: 'La fenêtre écrivait trop souvent, elle a été arrêtée.',
    failed: (why: string) => `La fenêtre ne s’est pas ouverte. ${why}`,
    fullscreen: 'Plein écran',
    inline: 'Quitter le plein écran',
    close: 'Fermer la fenêtre',
    frameTitle: (tool: string, server: string) => `Fenêtre « ${tool} », serveur « ${server} »`,
    asked: (list: string) => `La fenêtre a besoin de plus d’adresses : ${list}. Vous pouvez les autoriser dans « Connexions ».`,
    callTitle: 'La fenêtre demande à lancer un outil',
    callOk: 'Lancer',
    messageTitle: 'La fenêtre veut écrire dans la discussion',
    messageOk: 'Envoyer',
    linkTitle: 'Ouvrir le lien ?',
    linkText: (server: string, url: string) => `La fenêtre de « ${server} » ouvre ${url}`,
    linkOk: 'Ouvrir',
    declined: 'La personne n’a pas accepté.',
    appFrameTitle: (title: string) => `Fenêtre « ${title} »`,
    appFailed: (why: string) => `La fenêtre ne s’est pas ouverte : ${why}`,
    appNoResources: 'Une fenêtre d’application ne lit pas les ressources. Obtenez les données avec une fonction d’application.',
    appFileTooBig: 'L’image est trop grande pour la fenêtre.',
};

export default fr;

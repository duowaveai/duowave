// French: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const fr: PartialTranslation<typeof ru> = {
    title: 'Demander à l’IA',
    aboutStation: 'Le même modèle et les mêmes outils que l’enceinte, simplement sans elle.',
    aboutComputer: 'La même conversation qu’à la voix, simplement en texte et avec tous les serveurs connectés.',
    metaModel: 'modèle',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · outils MCP : ${tools}`,
    unreachable: 'DuoWave ne répond pas. Réessayez.',
    questionLabel: 'Question',
    placeholder: 'Par exemple : qu’avons-nous aujourd’hui dans Todoist ?',
    ask: 'Demander',
    restart: 'Recommencer',
    introStation:
        'Posez ce que vous demanderiez à l’enceinte : le modèle répond en mots et, si besoin, appelle les outils des serveurs connectés. Les commandes à l’enceinte elle-même ne sont pas exécutées ici.',
    introComputer:
        'Posez ce que vous demanderiez à la voix : le modèle répond en mots et, si besoin, appelle les outils des serveurs connectés. C’est la même conversation qu’avec le bouton « Dire ».',
    firstWord: (seconds: string) => `Premier mot en ${seconds} s`,
    outsideText: 'texte d’internet',
    waitingServer: 'En attente du serveur',

    sheet: {
        allow: 'Autoriser',
        decline: 'Refuser',
        open: 'Ouvrir',
        keep: 'Enregistrer dans Documents',
        details: 'Détails',
        fewer: 'Masquer les détails',
        always: 'Toujours autorisé',
        alwaysNote: 'Une telle étape ne demandera plus.',
        savedHere: 'Enregistré sur cet ordinateur',
        savedHere__mac: 'Enregistré sur ce Mac',
        allowed: 'Autorisé',
        declined: 'Refusé',
        failed: 'Ça n’a pas marché',
        noAnswer: 'Aucune réponse reçue',
        later: 'Pas maintenant',
        putOff: 'Reporté',
        unfold: (head: string) => `Déplier : ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Vous pouvez l’autoriser à la maison, dans la fenêtre DuoWave.',
        tapOnly: 'Par appui uniquement',
        working: 'Envoi de la réponse…',
    },
};

export default fr;

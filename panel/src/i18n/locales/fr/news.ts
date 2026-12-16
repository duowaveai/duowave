// French: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const fr: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Actualités de l’enceinte',
    opmlTitleOwn: 'Actualités de DuoWave',
    noNewFeeds: 'Le fichier ne contient aucun nouveau flux.',
    title: 'Actualités',
    checkBusy: 'Ouverture des flux…',
    check: 'Vérifier les flux',
    aboutSpeaker:
        'Dites « Quoi de neuf ? », et l’enceinte lit les titres de ces flux, que le modèle vous raconte. « Actualités du sport » et les autres thèmes du catalogue prennent les flux de leur thème. Sans flux, l’enceinte raconte les actualités.',
    aboutOwn:
        'Dites « Quoi de neuf ? », et DuoWave lit les titres de ces flux, que le modèle vous raconte. « Actualités du sport » et les autres thèmes du catalogue prennent les flux de leur thème. Sans flux, pas d’actualités.',
    yourFeeds: 'Vos flux',
    yourFeedsAside: (on: number, all: number) => `${on} sur ${all} activés`,
    noFeeds: 'Aucun pour l’instant : ajoutez-en un dans le catalogue ci-dessous, ou le vôtre par son adresse.',
    feedLabel: (name: string) => `Flux ${name}`,
    remove: 'Retirer',
    catalog: 'Catalogue',
    topics: 'Thèmes du catalogue',
    readingCatalog: 'Lecture du catalogue…',
    added: 'Ajouté',
    add: 'Ajouter',
    catalogNote: 'Le catalogue est construit à partir de listes ouvertes (awesome-rss-feeds, Wikidata) et des propres flux des publications. Chaque flux a été vérifié depuis la maison.',
    ownFeed: 'Votre propre flux',
    addressLabel: 'Adresse du flux RSS ou Atom',
    addressPlaceholder: 'Adresse RSS ou Atom : https://…',
    look: 'Aperçu',
    headlines: (count: number, first: string) => `Il contient ${count} titres pour le moment. Les premiers : ${first}`,
    topicLabel: 'Thème du flux',
    noTopic: 'Sans thème',
    alreadyHave: 'Déjà ajouté',
    opmlTitle: 'Depuis un autre lecteur',
    opmlNote: 'Importez vos flux d’un autre lecteur via un fichier OPML, ou exportez les vôtres pour celui-ci.',
    opmlReading: 'Lecture…',
    opmlImport: 'Ouvrir un fichier OPML',
    opmlExport: 'Enregistrer un fichier OPML',
};

export default fr;

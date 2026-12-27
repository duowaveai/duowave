// French: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Annoter',
    ready: 'Terminé',
    title: 'Annotations',
    startOn: (title) => `Annoter « ${title} »`,
    empty: 'Montrez un endroit du fichier et écrivez quoi en faire. Les annotations se rassemblent ici.',
    none: 'Aucune annotation.',
    waiting: 'Pas encore envoyées',
    sent: 'Envoyées',
    count: (count) => `${count} ${plural(count, { one: 'annotation', many: 'annotations', other: 'annotations' })}`,
    inFiles: (count) => `dans ${count} ${plural(count, { one: 'fichier', many: 'fichiers', other: 'fichiers' })}`,
    send: 'Envoyer',
    sendAll: 'Tout envoyer',
    toList: 'Ajouter à la liste',
    drop: (n) => `Retirer l’annotation ${n}`,
    more: (count) => `Encore ${count}`,

    // The place.
    mark: (n, words) => (words ? `Annotation ${n} : ${words}` : `Annotation ${n}`),
    fresh: 'Nouvelle annotation',
    page: (page) => `Page ${page}`,
    cell: (cell) => `cellule ${cell}`,
    cells: (from, to) => `cellules ${from}–${to}`,
    part: 'Une partie de la page',
    whole: 'Tout le fichier',
    all: 'Tout',
    answerOf: (n) => `Réponse à la question ${n}`,
    secondOrWhole: 'Cette seconde ou tout le fichier',
    unpick: 'Oublier l’endroit',

    // The line.
    show: {
        picture: 'Touchez un endroit de la photo',
        first: 'Touchez un endroit de la page',
        pdf: 'Touchez un endroit de la page',
        page: 'Touchez un endroit de la page',
        text: 'Sélectionnez des mots ou un paragraphe',
        markdown: 'Sélectionnez des mots ou un paragraphe',
        document: 'Sélectionnez des mots ou un paragraphe',
        message: 'Sélectionnez des mots ou un paragraphe',
        table: 'Touchez une cellule',
        film: 'Touchez l’image ou écrivez',
        sound: 'Glissez sur la piste',
    },
    here: 'Que changer ici ?',
    toWhole: 'Que faire de tout le fichier ?',
    change: 'Modifier l’annotation',
    answer: 'Votre réponse',
    noRoom: {
        many: 'On envoie 50 annotations au plus à la fois. Envoyez celles-ci et commencez une nouvelle liste.',
        long: 'Trop long pour une annotation, 1000 caractères au plus.',
        all: 'Il y a déjà trop de texte dans les annotations. Envoyez celles-ci et commencez une nouvelle liste.',
    },

    // The track of a film or a sound.
    play: 'Lire',
    pause: 'Pause',
    track: 'Temps',

    // The task that makes them.
    doing: 'Modifications en cours',

    // What became of it.
    states: { wait: 'En attente', done: 'Fait', asks: 'Réponse attendue', left: 'Pas fait', said: 'Réponse dans le chat' },
    was: 'Avant',
    became: 'Après',
    compare: 'Comparer les versions',
};

export default words;

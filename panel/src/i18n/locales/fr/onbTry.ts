// French: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const fr: PartialTranslation<typeof ru> = {
    title: 'Essayez de dire',
    howComputer: 'Dites-le vous-même ou touchez une ligne — je montrerai ce que ça donne. Pendant que DuoWave travaille, vous pouvez continuer à parler.',
    howStation: 'Dites-le à l’enceinte — le résultat s’affiche ici, sur le bureau. Touchez une ligne pour voir ce que ça donne.',
    wake: { station: 'le mot de l’enceinte', computer: 'Deevi' },
    readyTitle: 'Tout n’est pas encore prêt',
    setupInstalling: (title: string, done: number, total: number) => `${title} s’installe encore : ${done} sur ${total} prêts.`,
    setupWakeMeanwhile: (wake: string) => `En attendant, dites « ${wake} ».`,
    setupWordWaits: (word: string) => `Le mot « ${word} » s’activera quand vous choisirez Réflexion : il n’est entendu qu’en mode « Enceinte + votre IA ».`,
    setupNoThinking: (name: string) => `Le personnage « ${name} » est choisi, mais l’enceinte répond pour l’instant. Il parlera quand vous choisirez Réflexion.`,
    setupVoiceAway: (name: string) => `La voix de « ${name} » ne sort que d’un ordinateur Turbo. Tant qu’il n’y en a pas, les réponses utilisent la voix de l’enceinte.`,
    ask: (name: string, text: string) => `« ${name}, ${text} »`,

    keyAlt: '⌥',
    keySpace: 'Espace',
    keyBody: 'Maintenez et parlez, relâchez et DuoWave réfléchit. Ou utilisez le bouton vert clair dans le dock.',
    stationChip: (name: string) => `« ${name}, … »`,
    stationBody: 'Parlez à l’enceinte comme d’habitude. Ce qui est fait s’affiche ici, sur le bureau.',

    stageLabel: 'Comment ça se passe',
    again: 'Encore',

    demos: {
        widget: { phrase: 'fais un widget avec le cours du dollar', kind: 'un widget en une minute — puis on lui parle' },
        game: { phrase: 'fais un jeu — un serpent néon', kind: 'un jeu à partir d’une description — s’ouvre dans une fenêtre' },
        search: { phrase: 'cherche ce qui passe au cinéma', kind: 'recherche sur le web — réponse en voix et en carte' },
        memory: { phrase: 'retiens : Mia est allergique aux noix', kind: 'mémoire — partagée par tous les personnages' },
        links: { phrase: 'que sais-tu de Mia ?', kind: 'liens — qui est qui pour qui' },
        sleep: {
            phrase: 'qu’as-tu compris pendant la nuit ?',
            phraseStation: 'qu’as-tu compris pendant la nuit ?',
            kind: 'sommeil — la nuit, DuoWave range',
        },
    },

    status: {
        hearing: 'J’écoute…',
        busy: 'Je travaille, vous pouvez continuer à parler',
        done: 'Terminé',
        thinking: 'Réflexion…',
        asleep: 'Endormi · en train de rêver',
        awake: 'Réveillé',
        station: (status: string) => `Enceinte · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Nouveau widget · dessin…',
        name: 'Cours du dollar',
        kind: 'widget',
        price: '92,40 ₽',
        change: '▲ 0,3 % aujourd’hui',
        euro: '€',
        euroPrice: '99,80 ₽',
        euroChange: '▼ 0,1 %',
        making: 'Je crée le widget « Cours du dollar »…',
        ready: 'Terminé. Le poser sur le bureau ?',
        toDesk: 'Sur le bureau',
        tryOn: 'Essayer',
        landed: 'Le widget est sur le bureau. Vous pouvez maintenant lui parler.',
        talk: 'ajoute l’euro et préviens-moi si le dollar dépasse 95',
        watch: 'Euro ajouté. Je surveille : je vous préviendrai si le dollar dépasse 95 ₽',
        helpTitle: 'Vous pouvez parler au widget',
        help1: 'quel est le cours maintenant ?',
        help1Tail: ' — une réponse en voix avec des données fraîches',
        help2: 'agrandis-le',
        help2Tail: ' — refait le widget : la nouvelle version arrive sur le bureau en environ une minute',
        help3: 'remets comme avant',
        help3Tail: ' — ramène la version précédente',
        helpNote: 'Le cours se met à jour tout seul ; la réponse en voix utilise des données fraîches.',
    },

    game: {
        workshop: 'Atelier · Serpent néon',
        codeComment: '// terrain 20×20, le serpent grandit avec la nourriture',
        todo1: 'Terrain 20×20 et nourriture',
        todo2: 'Commandes par les flèches',
        todo3: 'Score et record',
        todoCheck: 'Je vérifie que tout fonctionne…',
        name: 'Serpent néon',
        score: 'Score 3 · record 12',
        keys: 'Flèches pour diriger, espace pour la pause',
        making: 'Je crée le jeu « Serpent néon »…',
        done: 'Terminé : le jeu est dans Applications.',
        play: 'Jouer',
    },

    search: {
        searching: 'Je cherche sur le web…',
        source1: 'programme de la ville',
        source2: 'sites des cinémas',
        source3: 'avis des spectateurs',
        note: 'Activez la recherche web dans Applications → Connexions : Exa ou Apify — ou choisissez un modèle avec recherche.',
        title: 'À l’affiche',
        sources: '3 sources · Exa',
        film1: '« Port tranquille »',
        film1About: 'drame · 2 h 05 min',
        film2: '« Le Facteur des étoiles »',
        film2About: 'animation · 1 h 32 min',
        film3: '« Dernière traversée »',
        film3About: 'thriller · 1 h 58 min',
        reply: '« Trois films passent en ce moment. Voulez-vous que je vous en raconte un ? »',
        suggest: 'En faire un widget « Programme » ?',
        make: 'Créer',
    },

    memory: {
        saved: 'Retenu : Mia est allergique aux noix',
        undo: 'Annuler',
        ask: 'que préparer pour le dîner ?',
        reply: '« Des pâtes aux légumes et au fromage — sans noix, Mia peut en manger. Envoyer la recette ? »',
        homeTitle: 'La mémoire vit chez vous',
        homeBody:
            'Elle est conservée et triée sur l’enceinte ou l’ordinateur, pas dans le cloud de quelqu’un d’autre. Un modèle dans le cloud ne reçoit que ce qu’il faut pour répondre — vous pouvez le voir dans la fenêtre Mémoire. Pour ne rien envoyer du tout, choisissez un modèle sur l’ordinateur.',
        homeNote: 'La mémoire est partagée par tous les personnages de la maison. Toute entrée peut être effacée — « oublie les noix ».',
    },

    links: {
        main: 'Mia · fille',
        allergy: 'allergie aux noix · nouveau',
        brother: 'frère — Pete',
        cat: 'chat Peach',
        birthday: 'anniversaire — 3 mars',
        infer: 'déduction : se lève à 7 h en semaine',
        why: 'pourquoi : réveil à 7:00 cinq jours de suite',
        reply: '« Mia est votre fille, elle est allergique aux noix. Son frère est Pete, le chat est Peach, son anniversaire est le 3 mars. »',
        more: 'Liens — qui est qui pour qui, avec les dates. Le violet est une déduction : acceptez-la ou refusez-la dans la fenêtre Mémoire.',
    },

    sleep: {
        time: '04:00 · tout le monde dort à la maison',
        dream: 'DuoWave rêve : il repasse la journée.',
        row1: 'Fusion des doublons : « Mia ne mange pas de noix » et « Mia a une allergie »',
        row2: 'Pete a changé d’école — l’ancienne fermée avec une date',
        row3: '« Vendredi » est devenu une date : 21 novembre',
        row4: 'Résumé de la journée écrit dans le journal',
        title: 'Pendant la nuit',
        where: 'fenêtre Mémoire',
        summary: '2 doublons fusionnés · 1 fait périmé · une date au lieu de « vendredi »',
        infer: 'déduction : le vendredi, c’est pizza',
        accept: 'Accepter',
        reject: 'Refuser',
        note: 'Le sommeil reste désactivé tant que vous ne l’activez pas : Mémoire → Paramètres. Tout changement de la nuit peut être annulé.',
    },

    phone: {
        widget: {
            title: 'Le widget « Cours du dollar » est sur le bureau',
            body: 'Ensuite vous lui parlez : « quel est le cours maintenant ? », « ajoute l’euro », « agrandis-le ».',
            grey: '',
        },
        game: {
            title: 'Le jeu est dans Applications',
            body: 'Il s’ouvre sur le téléphone avec des commandes par glissement. Pour le modifier — « rends le serpent plus rapide ».',
            grey: '',
        },
        search: {
            title: 'Une carte « À l’affiche »',
            body: 'Trois films avec genre et durée, plus une réponse en voix.',
            grey: 'Activez la recherche web dans Applications → Connexions : Exa ou Apify — ou un modèle avec recherche.',
        },
        memory: {
            title: 'Retenu',
            body: 'Ensuite, « que préparer pour le dîner ? » obtient une réponse sans noix.',
            grey: 'La mémoire vit chez vous, sur l’enceinte ou l’ordinateur. Un modèle dans le cloud ne reçoit que le nécessaire pour répondre.',
        },
        links: {
            title: 'Mia — fille',
            body: 'Allergie aux noix · frère Pete · chat Peach · anniversaire le 3 mars. Déduction : se lève à 7 h en semaine.',
            grey: '',
        },
        sleep: {
            title: 'Pendant la nuit',
            body: '2 doublons fusionnés, 1 fait périmé, « vendredi » est devenu une date. La déduction « le vendredi, c’est pizza » — acceptez ou refusez.',
            grey: 'Le sommeil reste désactivé tant que vous ne l’activez pas : Mémoire → Paramètres.',
        },
    },
};

export default fr;

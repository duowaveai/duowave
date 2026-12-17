// French: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'étape', other: 'étapes' });

const fr: PartialTranslation<typeof ru> = {
    reading: 'Lecture…',
    notHere: 'Le contrôle de l’écran fonctionne dans l’application DuoWave sur un Mac avec Apple silicon.',

    // Model
    modelSection: 'Modèle',
    modelTitle: 'Dexter-1',
    phaseOff: 'Désactivé',
    phaseMissing: 'Non téléchargé',
    phaseInstalling: 'Téléchargement',
    phaseReady: 'Téléchargé, endormi jusqu’à une commande',
    onDisk: (size: string) => `${size} sur le disque`,
    phaseStarting: 'Démarrage',
    phaseRunning: 'En marche',
    sleepTitle: 'Le modèle s’endort',
    sleepSub: 'Un modèle endormi libère environ 4,2 Go de mémoire ; la première commande après le sommeil attend son démarrage, jusqu’à une minute.',
    sleepNeverSub: 'Le modèle ne dort jamais et garde environ 4,2 Go de mémoire, mais les commandes démarrent tout de suite.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Après ${minutes} min sans commandes` : `Après ${minutes / 60} h sans commandes`),
    sleepNever: 'Jamais',
    phaseFailed: 'N’a pas démarré',
    download: (size: string) => `Télécharger, ${size}`,
    phaseOutdated: 'Une nouvelle version est disponible',
    update: (size: string) => `Mettre à jour, ${size}`,
    updateNote: (size: string) => `Une nouvelle version de Dexter est disponible. Le modèle est déjà sur le disque : seuls ses programmes se téléchargent, ${size}.`,
    cancel: 'Annuler',
    retry: 'Réessayer',
    stepChecking: 'Vérification de l’ordinateur',
    stepServer: 'Préparation de l’environnement du serveur Dexter',
    stepClient: 'Préparation de l’environnement du client Dexter',
    stepModel: (got: string, total: string) => `Téléchargement du modèle : ${got} sur ${total}`,
    stepVerifying: 'Vérification des fichiers',
    downloadNote: (size: string) =>
        `Seuls Dexter-1 et son environnement se téléchargent, ${size}. L’ouïe, la voix et la réflexion sont celles déjà choisies dans DuoWave. Pendant que le modèle travaille, il occupe environ 4,2 Go de mémoire ; sans commandes, il s’endort : quand, cela se choisit ci-dessous.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} Go de mémoire`,
    machineChip: 'Mac',
    checkAgain: 'Vérifier à nouveau',
    notThisMac: 'Pas sur cet ordinateur : le contrôle de l’écran demande un Mac avec Apple silicon.',
    lowMemory: 'Trop peu de mémoire : il en faut 8 Go ou plus.',
    tightOn: 'Activer quand même',
    tightText: (memory: number) => `La mémoire est juste, ${memory} Go : le contrôle de l’écran démarre, mais les autres programmes le sentiront.`,
    paused: 'Le serveur Dexter s’est arrêté trois fois en cinq minutes et attend.',
    remove: 'Supprimer le modèle',
    removeAsk: 'Supprimer le modèle Dexter-1 ?',
    removeText: 'Le modèle et son environnement disparaissent. Seul un nouveau téléchargement les ramène.',

    // Permissions
    permissionsSection: 'Autorisations macOS',
    accessibility: 'Accessibilité',
    accessibilitySub: 'Cliquer et taper dans d’autres programmes.',
    screen: 'Enregistrement de l’écran',
    screenSub: 'Voir l’écran pour savoir où cliquer.',
    allowed: 'Autorisé',
    allow: 'Autoriser',
    permissionHint: 'Si le système n’a pas demandé, activez DuoWave dans les « Réglages Système » qui se sont ouverts. L’enregistrement de l’écran peut ne marcher qu’après le redémarrage de DuoWave.',

    // Shared with DuoWave
    sharedSection: 'Partagé avec DuoWave',
    thinkingTitle: 'Réflexion pour l’écran',
    thinkingNone: 'Aucun modèle choisi : choisissez-en un dans « Modèle ».',
    online: 'par internet',
    noPictures: 'Ce modèle ne voit pas les images. Le contrôle de l’écran demande un modèle qui les voit.',
    hearingVoice: 'Ouïe et voix des réponses',
    hearingVoiceSub: 'Les mêmes que dans « Voix et ouïe ».',
    open: 'Ouvrir',

    // How to call it
    callSection: 'Comment l’appeler',
    keyTitle: 'Sa propre touche',
    keySub: 'Maintenez-la et parlez : la phrase devient tout de suite une commande pour l’écran.',
    keyChange: 'Modifier',
    keyTaken: 'Une autre programme utilise cette touche : choisissez-en une autre.',
    keyUnreadable: 'Ce n’est pas une touche : choisissez-en une autre.',
    voiceTitle: 'À la voix',
    voiceSub: 'Commencez par « Sur l’ordinateur » : « Sur l’ordinateur, ouvre Notes ». Ou appuyez sur « Contrôle à la voix » : chaque phrase devient une commande jusqu’à ce que vous disiez « assez ».',
    listen: 'Contrôle à la voix',
    listeningTitle: 'À l’écoute des commandes',
    listeningSub: 'Chaque phrase est une commande pour l’écran. Dites « assez » ou appuyez sur le bouton pour finir.',
    listenStop: 'Assez',
    listenOnTitle: 'Continuer d’écouter après une commande',
    listenOnSub: 'Après une commande à la voix, le micro reste allumé. Pendant que l’écran travaille, vous pouvez le corriger, demander « qu’est-ce que tu fais ? » ou dire « ensuite … ». Dites « assez » pour terminer.',
    aloudTitle: 'Répondre à voix haute',
    aloudSub: 'L’écran dit ses réponses à voix haute. Désactivé, elles s’affichent sur l’îlot, et une notification indique la fin du travail.',
    commandTitle: 'Ou l’écrire',
    commandPlaceholder: 'Par exemple : ouvre Notes et crée une note « Acheter du pain »',
    commandGo: 'Faire',
    commandTry: 'Essayer sans appuyer',
    commandTryHint: 'Une étape sur le vrai écran : ce que le modèle appuierait est marqué dessus, rien n’est appuyé',

    // Safety
    safetySection: 'Sécurité',
    mayTitle: 'Ce qui est permis sur l’écran',
    maySub: 'Envoyer, acheter ou supprimer : seulement avec votre oui.',
    whoTitle: 'Qui peut l’appeler à la voix',
    whoValue: 'Vous seul',
    whoStations: 'Vous et les enceintes de la maison',
    whoSub: 'Depuis ce Mac : sa propre touche, le bouton et les mots « Sur l’ordinateur … ». Pas depuis les enceintes.',
    whoStationsSub: 'Depuis ce Mac et les enceintes de la maison : « Alice, sur l’ordinateur … ».',
    whoStationsWarn: 'Les voix ne sont pas encore distinguées : quiconque est près d’une enceinte pourrait donner une commande à l’écran.',
    phonesTitle: 'Téléphones',
    phonesSub: "Des commandes vocales pour l’écran depuis les téléphones de la maison, à la maison comme ailleurs. Envoyer, acheter ou supprimer : seulement sur ce Mac.",

    // A work acts
    actingTitle: 'DuoWave contrôle l’écran',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} faite${done > 1 ? 's' : ''}` : line),
    actingStarted: 'Démarrage',
    stop: 'Arrêter',
    escapeHint: 'Échap ou votre propre souris l’arrête aussi.',

    // The rights sheet
    rightAct: 'Cliquer et taper',
    rightActSub: 'Dans les applications sans règle propre ci-dessous.',
    rightOpen: 'Ouvrir des applications',
    rightDangerous: 'Envoyer, acheter, supprimer',
    rightDangerousSub: 'Seulement avec votre « oui » dans la fenêtre DuoWave : jamais à la voix, jamais dans la pastille.',
    rightOnline: 'Montrer l’écran à un modèle par internet',
    rightOnlineSub: 'Quand la réflexion tourne ailleurs que sur ce Mac, les captures d’écran partent là-bas.',
    passwords: 'Mots de passe et données de cartes',
    passwordsSub: 'Vous seul les tapez.',
    never: 'Jamais',
    appsTitle: 'Applications',
    appsNone: 'Une règle apparaît ici après une réponse « Toujours » à la question « Cliquer et taper dans … ? ». La question vient quand « Cliquer et taper » est sur « Demander ».',
    appRemove: 'Retirer',
    neverApps: 'DuoWave, Trousseau et Mots de passe : jamais, quoi qu’il y ait dans le réglage.',
    limitsTitle: 'Limites',
    steps: 'Étapes par commande',
    minutes: 'Minutes par commande',

    // The key
    keyWindow: 'La touche du contrôle de l’écran',
    keyRecord: 'Enregistrer',
    keyPress: 'Appuyez sur la combinaison',
    keyCancel: 'Annuler',
    keyNeedsModifier: 'Il faut une combinaison avec ⌃, ⌥ ou ⌘.',
    keyUnknown: 'Cette touche ne peut pas être prise.',
    keyDefault: (label: string) => `Comme avant : ${label}`,
    keyHint: 'Maintenez-la pendant que vous parlez. Relâchez, et DuoWave commence.',

    // The switch
    onTitle: 'Contrôle de l’écran sur ce Mac',
    onSub: 'DuoWave clique et tape sur l’écran à votre commande. Le modèle Dexter-1 tourne sur ce Mac.',
    experimental: 'Fonction expérimentale',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Étapes de la commande',
    notesTitle: 'Notes pour les applications',
    notesSub: 'Des indices que DuoWave lit pendant qu’il travaille dans une application.',
    notesHint: 'Chaque ligne est une note, cinq au plus par application. Les notes ne remplacent jamais les questions de « Ce qui est permis sur l’écran ».',
    notesNoApps: 'Les applications apparaissent ici une fois que DuoWave y a travaillé et que vous avez répondu « Toujours ».',
    notesPlaceholder: 'Par exemple : répondre seulement dans les discussions privées',
    notesSave: 'Enregistrer',
    notesCancel: 'Annuler',
    notesDelete: 'Supprimer les notes',
    notesWith: 'Avec des notes',
    notesAdd: 'Ajouter une application',
    notesPick: 'Choisissez une application',
    // The layer over the screen: the question in place
};

export default fr;

// French: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const fr: PartialTranslation<typeof ru> = {
    attention: 'À regarder',
    hearing: 'Ouïe',
    whereHere: 'ici',
    whereHelper: 'auxiliaire',
    whereCloud: 'cloud',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Voix',
    and: 'et',
    // The state on the right
    works: 'fonctionne',
    broken: 'ne fonctionne pas',
    notChosen: 'non choisie',
    limit: 'limite',
    look: 'à vérifier',
    preparing: (percent: number | null) => (percent === null ? 'en préparation' : `en préparation, ${percent} %`),
    off: 'éteint',
    starting: 'démarrage',
    downloading: (percent: number | null) => (percent === null ? 'téléchargement' : `téléchargement, ${percent} %`),
    stopping: 'arrêt',
    failed: 'échec',
    paused: 'attend « Réessayer »',
    notHere: 'pas sur cet ordinateur',
    // Hearing
    hearHere: 'Reconnaît la parole sur cet ordinateur',
    hearHereStation: 'L’enceinte reconnaît la parole elle-même',
    hearBy: (name: string) => `« ${name} » reconnaît la parole`,
    hearCloud: (name: string) => (name ? `La parole est reconnue dans le cloud, ${name}` : 'La parole est reconnue dans le cloud'),
    hearYandex: 'Le cloud de l’enceinte reconnaît la parole',
    hearNone: 'Personne ne reconnaît la parole pour le moment',
    // Model
    whereHearing: 'Où la parole est reconnue',
    whereVoice: 'Où la voix sonne',
    whereModel: 'Où le modèle réfléchit',
    whereAbout: 'L’appareil choisi fonctionne tant qu’il est connecté. Sinon, la maison prend le suivant dans l’ordre.',
    whereHome: 'Comme la maison décide',
    whereHomeSub: 'Selon l’ordre des Turbos dans « Appareils »',
    whereNow: 'Fonctionne actuellement',
    whereAway: 'Non connecté',
    modelAuto: (provider: string) => `${provider}, DuoWave choisit lui-même le modèle rapide et le modèle intelligent`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, rapide ${fast}, intelligent ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Rapide dans ${fastProvider}, intelligent dans ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Depuis les paramètres de lancement : ${title}, ${model}`,
    modelNone: 'Aucun modèle choisi pour le moment',
    // Voice
    speakHere: 'Répond à voix haute sur cet ordinateur',
    speakHereStation: 'L’enceinte répond à voix haute elle-même',
    speakBy: (name: string) => `« ${name} » répond à voix haute`,
    speakCloud: (name: string) => (name ? `La voix vient du cloud, ${name}` : 'La voix vient du cloud'),
    speakAlice: 'Répond avec la voix de l’enceinte',
    speakNone: 'Personne ne répond à voix haute pour le moment',
    // Agent
    agentBox: 'Dans sa propre machine Linux sur cet ordinateur',
    agentElsewhere: 'Il n’y a pas encore d’agent intégré pour cet ordinateur. Vous pouvez connecter votre propre agent sur la page « Agent ».',
    // Connections
    connectedNone: 'Rien n’est encore connecté',
    connectedMore: (names: string, more: number) => `${names} et ${more} autres`,
    connectedCount: (n: number) => `${n} connectés`,
    connectedZero: 'aucun',
    // Devices
    count: (n: number) => (['un', 'deux', 'trois', 'quatre'][n - 1] ?? String(n)),
    hears: 'entend',
    thinks: 'réfléchit',
    speaks: 'parle',
    thisComputer: 'Cet ordinateur',
    offline: (n: number) => `non connectés : ${n}`,
    // This computer
    launchAtLogin: 'Démarrer à l’ouverture de session',
    launchAtLoginSub: 'DuoWave démarre avec l’ordinateur et fonctionne en arrière-plan.',
    keepAwake: 'Garder l’ordinateur éveillé',
    keepAwakeSub: 'L’agent termine les travaux pendant votre absence. L’écran peut s’éteindre.',
};

export default fr;

// French: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const fr: PartialTranslation<typeof ru> = {
    attention: 'À regarder',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'ne fonctionne pas',
    notChosen: 'non choisie',
    limit: 'limite',
    look: 'à vérifier',
    preparing: (percent: number | null) => (percent === null ? 'en préparation' : `en préparation, ${percent} %`),
    // Hearing
    // Model
    whereHearing: 'Où la parole est reconnue',
    whereVoice: 'Où la voix sonne',
    whereModel: 'Où le modèle réfléchit',
    whereAbout: 'L’appareil choisi fonctionne tant qu’il est connecté. Sinon, la maison prend le suivant dans l’ordre.',
    whereHome: 'Comme la maison décide',
    whereHomeSub: 'Selon l’ordre des Turbos dans « Appareils »',
    whereNow: 'Fonctionne actuellement',
    whereAway: 'Non connecté',
    // Voice
    // Agent
    // Connections
    nobody: 'Personne',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave choisit les modèles',
    modelPair: (fast: string, smart: string) => `Rapide ${fast}, intelligent ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Rien n’est encore connecté',
    connectedMore: (names: string, more: number) => `${names} et ${more} autres`,
    // Devices
    // This computer
    launchAtLogin: 'Démarrer à l’ouverture de session',
    launchAtLoginSub: 'DuoWave démarre avec l’ordinateur et fonctionne en arrière-plan.',
    launchAtLoginSub__mac: 'DuoWave démarre avec le Mac et fonctionne en arrière-plan.',
    keepAwake: 'Garder l’ordinateur éveillé',
    keepAwake__mac: 'Garder le Mac éveillé',
    keepAwakeSub: 'L’agent termine les travaux pendant votre absence. L’écran peut s’éteindre.',
};

export default fr;

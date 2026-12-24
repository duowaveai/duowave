// Texts of the one interface (docs/plans/one-interface.md): «Обзор» of the settings (screens/set/overview.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/setMain';

const en: Translation<typeof ru> = {
    attention: 'Worth a look',
    hearing: 'Hearing',
    whereHere: 'here',
    whereHelper: 'helper',
    whereCloud: 'cloud',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Voice',
    and: 'and',
    // The state on the right
    works: 'works',
    broken: 'not working',
    notChosen: 'not chosen',
    limit: 'limit',
    look: 'needs a look',
    preparing: (percent: number | null) => (percent === null ? 'getting ready' : `getting ready, ${percent}%`),
    off: 'off',
    starting: 'starting',
    downloading: (percent: number | null) => (percent === null ? 'downloading' : `downloading, ${percent}%`),
    stopping: 'stopping',
    failed: 'failed',
    paused: 'waits for “Retry”',
    notHere: 'not on this computer',
    // Hearing
    hearHere: 'Recognises speech on this computer',
    hearHereStation: 'The speaker itself recognises speech',
    hearBy: (name: string) => `“${name}” recognises speech`,
    hearCloud: (name: string) => (name ? `Speech is recognised in the cloud, ${name}` : 'Speech is recognised in the cloud'),
    hearYandex: 'The speaker’s cloud recognises speech',
    hearNone: 'Nobody recognises speech now',
    // Model
    whereHearing: 'Where speech is recognised',
    whereVoice: 'Where the voice sounds',
    whereModel: 'Where the model thinks',
    whereAbout: 'The chosen device works while it is connected. When it is not, the home takes the next one in order.',
    whereHome: 'As the home decides',
    whereHomeSub: 'By the order of the Turbos in “Devices”',
    whereNow: 'Works now',
    whereAway: 'Not connected',
    modelAuto: (provider: string) => `${provider}, DuoWave picks the fast and the smart model itself`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, fast ${fast}, smart ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Fast in ${fastProvider}, smart in ${smartProvider}`,
    modelEnv: (title: string, model: string) => `From the launch settings: ${title}, ${model}`,
    modelNone: 'No model is chosen yet',
    // Voice
    speakHere: 'Answers aloud on this computer',
    speakHereStation: 'The speaker itself answers aloud',
    speakBy: (name: string) => `“${name}” answers aloud`,
    speakCloud: (name: string) => (name ? `The voice comes from the cloud, ${name}` : 'The voice comes from the cloud'),
    speakAlice: 'Answers in the speaker’s voice',
    speakNone: 'Nobody answers aloud now',
    // Agent
    agentBox: 'In its own Linux machine on this computer',
    agentElsewhere: 'There is no built-in agent for this computer yet. You can connect your own agent on the “Agent” page.',
    // Connections
    connectedNone: 'Nothing is connected yet',
    connectedMore: (names: string, more: number) => `${names} and ${more} more`,
    connectedCount: (n: number) => `${n} connected`,
    connectedZero: 'none',
    // Devices
    count: (n: number) => (['one', 'two', 'three', 'four'][n - 1] ?? String(n)),
    hears: 'hears',
    thinks: 'thinks',
    speaks: 'speaks',
    thisComputer: 'This computer',
    offline: (n: number) => `offline: ${n}`,
    // This computer
    launchAtLogin: 'Start at login',
    launchAtLoginSub: 'DuoWave starts with the computer and works in the background.',
    keepAwake: 'Keep the computer awake',
    keepAwakeSub: 'The agent finishes works while you are away. The screen may go dark.',
};

export default en;

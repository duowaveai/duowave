// Texts of «Дом» (docs/plans/one-interface.md): the cards of who does what and what is connected (screens/who-does.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/setMain';

const en: Translation<typeof ru> = {
    attention: 'Worth a look',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'not working',
    notChosen: 'not chosen',
    limit: 'limit',
    look: 'needs a look',
    preparing: (percent: number | null) => (percent === null ? 'getting ready' : `getting ready, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Where speech is recognised',
    whereVoice: 'Where the voice sounds',
    whereModel: 'Where the model thinks',
    whereAbout: 'The chosen device works while it is connected. When it is not, the home takes the next one in order.',
    whereHome: 'As the home decides',
    whereHomeSub: 'By the order of the Turbos in “Devices”',
    whereNow: 'Works now',
    whereAway: 'Not connected',
    // Voice
    // Agent
    // Connections
    nobody: 'Nobody',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave picks the models',
    modelPair: (fast: string, smart: string) => `Fast ${fast}, smart ${smart}`,
    connectedNone: 'Nothing is connected yet',
    connectedMore: (names: string, more: number) => `${names} and ${more} more`,
    // Devices
    // This computer
    launchAtLogin: 'Start at login',
    launchAtLoginSub: 'DuoWave starts with the computer and works in the background.',
    launchAtLoginSub__mac: 'DuoWave starts with the Mac and works in the background.',
    keepAwake: 'Keep the computer awake',
    keepAwake__mac: 'Keep the Mac awake',
    keepAwakeSub: 'The agent finishes works while you are away. The screen may go dark.',
};

export default en;

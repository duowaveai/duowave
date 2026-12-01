// Texts: screens/cloud-speech.tsx — hearing and voice through a cloud (docs/plans/speaker-alone.md).

import type { Translation } from '../../types';
import type ru from '../ru/cloudSpeech';

const en: Translation<typeof ru> = {
    hearingTitle: 'Cloud hearing',
    voiceTitle: 'Cloud voice',
    hearingWindow: 'Hearing in the cloud',
    voiceWindow: 'Voice in the cloud',
    hearingAbout: 'A service on the internet recognizes speech, without the computer’s models and without the speaker’s cloud. Each phrase goes there as a request of its own.',
    voiceAbout: 'A service on the internet voices the answers, without the computer’s models and without the speaker’s cloud.',
    service: 'Service',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Own address',
    off: 'Off',
    model: 'Model',
    voice: 'Voice',
    url: 'Service address',
    urlHint: 'https://… /v1, OpenAI-compatible',
    keyOf: (service: string) => `${service} key`,
    keyShared: (service: string) => `The ${service} key is already here: the same as the model's.`,
    keySharedNote: 'This key is shared with the model: a new one replaces it there too.',
    keyOwn: 'The key is saved.',
    keyOptional: 'Key, if the service asks for one',
    newKey: 'New key',
    save: 'Save',
    check: 'Check',
    works: 'It works.',
    ready: 'works',
    notReady: 'not set up',
    fromEnv: 'Set in DuoWave’s .env. Save it here to manage it from the panel.',
    keyKept: 'The key is kept in DuoWave’s vault.',
    adminOnly: 'Only an administrator can set it up.',
    whereKey: 'Where to get a key',
    saved: 'Saved. It works from the next phrase.',
};

export default en;

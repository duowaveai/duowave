// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const tl: PartialTranslation<typeof ru> = {
    hearingTitle: 'Cloud hearing',
    voiceTitle: 'Cloud voice',
    hearingWindow: 'Hearing sa cloud',
    voiceWindow: 'Boses sa cloud',
    hearingAbout: 'Ang isang service sa internet ang kumikilala ng pananalita, nang walang mga Model ng computer at nang walang cloud ng Speaker. Bawat parirala ay pumupunta roon bilang hiwalay na request.',
    voiceAbout: 'Ang isang service sa internet ang nagbibigay-boses sa mga sagot, nang walang mga Model ng computer at nang walang cloud ng Speaker.',
    service: 'Service',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Sariling address',
    off: 'Off',
    model: 'Model',
    voice: 'Boses',
    url: 'Address ng service',
    urlHint: 'https://… /v1, compatible sa OpenAI',
    keyOf: (service: string) => `${service} key`,
    keyShared: (service: string) => `Nandito na ang ${service} key: pareho ng sa Model.`,
    keySharedNote: 'Shared ang key na ito sa Model: ang bago ay papalit doon din.',
    keyOwn: 'Na-save ang key.',
    keyOptional: 'Key, kung hinihingi ng service',
    newKey: 'Bagong key',
    save: 'I-save',
    check: 'I-check',
    works: 'Gumagana.',
    ready: 'gumagana',
    notReady: 'hindi pa naka-set up',
    fromEnv: 'Naka-set sa .env ng DuoWave. I-save dito para ma-manage mula sa Panel.',
    keyKept: 'Naka-store ang key sa vault ng DuoWave.',
    adminOnly: 'Admin lang ang pwedeng mag-set up nito.',
    whereKey: 'Saan kumuha ng key',
    saved: 'Na-save. Gumagana simula sa susunod na parirala.',
};

export default tl;

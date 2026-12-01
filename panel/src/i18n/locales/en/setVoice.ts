// Texts of the one interface (docs/plans/one-interface.md): setVoice, the page «Voice and hearing» (board SetVoice).
import type { Translation } from '../../types';
import type ru from '../ru/setVoice';

const en: Translation<typeof ru> = {
    hearing: 'Hearing',
    voice: 'Voice',
    whereHear: 'Where to recognize',
    whereHearLabel: 'Where to recognize speech',
    whereSpeak: 'Where to voice',
    whereSpeakLabel: 'Where to voice the answers',
    sideHere: 'On the computer',
    sideCloud: 'In the cloud',
    bridge: 'Listen through the internet while it downloads',
    cloudService: 'Service in the cloud',
    modelServing: 'Listening now',
    modelBetter: 'More accurate for your language',
    modelFirst: 'The first one for your language',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'downloaded',
    choose: 'Choose',
    download: 'Download',
    chooseModel: (title: string) => `Choose ${title}`,
    downloadModel: (title: string) => `Download ${title}`,
    languageNeeds: (language: string) => `The language “${language}” needs another model`,
    languageNeedsSub: 'It downloads once and starts by itself',
    allHearing: 'All hearing models',
    hearingModels: 'Hearing models',
    where: 'Where it works',
    whereCloud: 'In the cloud',
    whereYandex: 'The speaker’s cloud',
    whereNone: 'Nowhere yet',
    answerVoice: 'Answer voice',
    change: 'Change',
    noVoice: 'No voice',
    aliceVoice: 'Speaker',
    cloudVoice: 'Cloud voice',
    computerVoice: 'Computer voice',
    reading: 'Reading what hears and speaks now',
    samplePhrase: 'Hello! This is how the voice I answer with sounds.',
};

export default en;

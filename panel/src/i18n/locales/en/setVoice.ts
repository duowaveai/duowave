// Texts of the one interface (docs/plans/one-interface.md): setVoice, the page «Voice and hearing» (board SetVoice).
import type { Translation } from '../../types';
import type ru from '../ru/setVoice';

const en: Translation<typeof ru> = {
    hearing: 'Hearing',
    duowaveHears: 'In the cloud DuoWave hears, by your subscription. The sound of your phrases will go to DuoWave’s cloud.',
    bridge: 'Listen through the internet while it downloads',
    choose: 'Choose',
    downloadModel: (title: string) => `Download ${title}`,
    languageNeeds: (language: string) => `The language “${language}” needs another model`,
    languageNeedsSub: 'It downloads once and starts by itself',
    change: 'Change',
    aliceVoice: 'Speaker',
    samplePhrase: 'Hello! This is how the voice I answer with sounds.',
};

export default en;

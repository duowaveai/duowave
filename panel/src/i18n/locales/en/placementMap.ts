// Texts: screens/placement-map.tsx (the diagram of “Where the hub will run”; the desk reads “Hears · Thinks · Speaks” too).
import type { Translation } from '../../types';
import type ru from '../ru/placementMap';

const en: Translation<typeof ru> = {
    modelsTitle: 'Models and agents',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Cloud service',
    alice: 'Speaker',
    columnTitle: 'Speaker',
    columnSub: 'listens and speaks',
    computerTitle: 'Computer',
    pcOffSub: 'can be turned off',
    pcHelpsSub: 'helping',
    homeSubPc: 'speaker and computer on your network',
    captionPc: 'Hearing and voice work at home, on the computer. Only the request text goes out, to the model and the cloud service.',
    homeSubStation: 'just the speaker, no computer',
    captionStation: 'The hub runs on the speaker itself. The speaker or the cloud hears and speaks, as you choose, and a cloud model thinks.',
    homeSubTogether: 'speaker and computer together',
    captionTogether: 'While the computer is on, it recognises speech and speaks the answers. When it is off, the cloud or the speaker does it, so the speaker never goes silent.',
    capEar: 'Hearing',
    capVoice: 'Voice',
    capConn: 'Connections',
    silent: 'The voice has nowhere to go: the hub runs on the computer, and the computer is asleep.',
    mapLabel: (text: string) => `Diagram: where the voice goes. ${text}`,
    zoneHome: 'Home',
    zoneCloud: 'Cloud',
    zoneCloudSub: 'over the internet',
    legendHome: 'stays home',
    legendNet: 'over the internet',
    legendGateway: 'hub',
    legendSettings: 'settings',
    hears: 'Hears',
    thinks: 'Thinks',
    speaks: 'Speaks',
};

export default en;

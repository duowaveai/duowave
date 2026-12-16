// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const tl: PartialTranslation<typeof ru> = {
    hearing: 'Pandinig',
    voice: 'Boses',
    whereHear: 'Saan kakilalanin',
    whereHearLabel: 'Saan kakilalanin ang pananalita',
    whereSpeak: 'Saan sasabihin',
    whereSpeakLabel: 'Saan sasabihin ang mga sagot',
    sideHere: 'Sa computer',
    sideCloud: 'Sa cloud',
    bridge: 'Makinig through internet habang nagda-download',
    cloudService: 'Service sa cloud',
    modelServing: 'Nakikinig ngayon',
    modelBetter: 'Mas tumpak para sa wika mo',
    modelFirst: 'Ang una para sa wika mo',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'nai-download na',
    choose: 'Piliin',
    download: 'I-download',
    chooseModel: (title: string) => `Piliin ang ${title}`,
    downloadModel: (title: string) => `I-download ang ${title}`,
    languageNeeds: (language: string) => `Kailangan ng ibang Model ang wika na “${language}”`,
    languageNeedsSub: 'Isang beses lang itong magda-download, at magiging okay na mag-isa',
    allHearing: 'Lahat ng Model ng pandinig',
    hearingModels: 'Mga Model ng pandinig',
    where: 'Saan gumagana',
    whereCloud: 'Sa cloud',
    whereYandex: 'Cloud ng Speaker',
    whereNone: 'Wala pang kahit saan',
    answerVoice: 'Boses ng sagot',
    change: 'Palitan',
    noVoice: 'Walang boses',
    aliceVoice: 'Speaker',
    cloudVoice: 'Boses ng cloud',
    computerVoice: 'Boses ng computer',
    reading: 'Binabasa kung ano ang naririnig at sinasabi ngayon',
    samplePhrase: 'Kumusta! Ganito ang tunog ng boses na ginagamit ko sa pagsagot.',
};

export default tl;

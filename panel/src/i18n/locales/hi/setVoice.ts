// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const hi: PartialTranslation<typeof ru> = {
    hearing: 'सुनना',
    voice: 'आवाज़',
    whereHear: 'कहाँ पहचानें',
    whereHearLabel: 'बोली कहाँ पहचानें',
    whereSpeak: 'कहाँ बोलें',
    whereSpeakLabel: 'जवाब कहाँ बोलें',
    sideHere: 'कंप्यूटर पर',
    sideCloud: 'क्लाउड में',
    bridge: 'डाउनलोड होने तक इंटरनेट से सुनें',
    cloudService: 'क्लाउड में सेवा',
    modelServing: 'अभी सुन रहा है',
    modelBetter: 'आपकी भाषा के लिए ज़्यादा सटीक',
    modelFirst: 'आपकी भाषा के लिए पहला मॉडल',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    modelReady: 'डाउनलोड हो गया',
    choose: 'चुनें',
    download: 'डाउनलोड करें',
    chooseModel: (title: string) => `${title} चुनें`,
    downloadModel: (title: string) => `${title} डाउनलोड करें`,
    languageNeeds: (language: string) => `भाषा “${language}” के लिए दूसरा मॉडल चाहिए`,
    languageNeedsSub: 'एक बार डाउनलोड होगा और अपने आप चालू हो जाएगा',
    allHearing: 'सुनने के सारे मॉडल',
    hearingModels: 'सुनने के मॉडल',
    where: 'कहाँ काम करता है',
    whereCloud: 'क्लाउड में',
    whereYandex: 'स्पीकर का क्लाउड',
    whereNone: 'अभी कहीं नहीं',
    answerVoice: 'जवाब की आवाज़',
    change: 'बदलें',
    noVoice: 'आवाज़ नहीं है',
    aliceVoice: 'स्पीकर',
    cloudVoice: 'क्लाउड की आवाज़',
    computerVoice: 'कंप्यूटर की आवाज़',
    reading: 'पढ़ रहा हूँ कि अभी कौन सुनता और बोलता है',
    samplePhrase: 'नमस्ते! मैं जिस आवाज़ में जवाब देता हूँ, वह ऐसी सुनाई देती है.',
};

export default hi;

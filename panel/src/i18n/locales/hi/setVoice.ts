// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const hi: PartialTranslation<typeof ru> = {
    hearing: 'सुनना',
    duowaveHears: 'क्लाउड में DuoWave सुनता है, आपकी सब्सक्रिप्शन से। आपके वाक्यों की आवाज़ DuoWave के क्लाउड में जाएगी।',
    bridge: 'डाउनलोड होने तक इंटरनेट से सुनें',
    choose: 'चुनें',
    downloadModel: (title: string) => `${title} डाउनलोड करें`,
    languageNeeds: (language: string) => `भाषा “${language}” के लिए दूसरा मॉडल चाहिए`,
    languageNeedsSub: 'एक बार डाउनलोड होगा और अपने आप चालू हो जाएगा',
    change: 'बदलें',
    aliceVoice: 'स्पीकर',
    samplePhrase: 'नमस्ते! मैं जिस आवाज़ में जवाब देता हूँ, वह ऐसी सुनाई देती है.',
};

export default hi;

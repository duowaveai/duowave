// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const hi: PartialTranslation<typeof ru> = {
    hearingTitle: 'क्लाउड सुनना',
    voiceTitle: 'क्लाउड आवाज़',
    hearingWindow: 'क्लाउड में सुनना',
    voiceWindow: 'क्लाउड में आवाज़',
    hearingAbout: 'इंटरनेट का एक service बोली गई बात पहचानता है — बिना कंप्यूटर के मॉडल और बिना स्पीकर के क्लाउड के। हर वाक्य वहाँ अलग request के रूप में जाता है।',
    voiceAbout: 'इंटरनेट का एक service जवाबों को आवाज़ देता है — बिना कंप्यूटर के मॉडल और बिना स्पीकर के क्लाउड के।',
    service: 'Service',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'अपना पता',
    off: 'बंद',
    model: 'मॉडल',
    voice: 'आवाज़',
    url: 'Service का पता',
    urlHint: 'https://… /v1, OpenAI-compatible',
    keyOf: (service: string) => `${service} की कुंजी`,
    keyShared: (service: string) => `${service} की कुंजी पहले से है: मॉडल वाली ही वही।`,
    keySharedNote: 'यह कुंजी मॉडल के साथ साझा है: नई कुंजी वहाँ भी उसे बदल देगी।',
    keyOwn: 'कुंजी सेव हो गई।',
    keyOptional: 'कुंजी, अगर service माँगे',
    newKey: 'नई कुंजी',
    save: 'सेव करें',
    check: 'जाँचें',
    works: 'यह काम कर रहा है।',
    ready: 'काम कर रहा है',
    notReady: 'सेट नहीं है',
    fromEnv: 'DuoWave की .env में सेट है। पैनल से संभालने के लिए इसे यहाँ सेव करें।',
    keyKept: 'कुंजी DuoWave के vault में रखी जाती है।',
    adminOnly: 'इसे सिर्फ़ administrator सेट कर सकता है।',
    whereKey: 'कुंजी कहाँ से मिलेगी',
    saved: 'सेव हो गया। अगले वाक्य से काम करेगा।',
};

export default hi;

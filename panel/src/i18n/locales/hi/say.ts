// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const hi: PartialTranslation<typeof ru> = {
    title: 'बोलें',
    stationOnline: 'स्पीकर ऑनलाइन है',
    stationOffline: 'स्पीकर ऑफ़लाइन है',
    placeholder: 'क्या बोलें?',
    inputLabel: 'बोलने के लिए टेक्स्ट',
    sendLabel: 'बोलें',
    said: 'स्पीकर ने बोल दिया।',
    noAnswer: 'स्पीकर ने जवाब नहीं दिया। हो सकता है कि वह अभी व्यस्त हो, फिर से कोशिश करें।',
    noSession: 'स्पीकर से कोई लाइव सेशन नहीं है।',
    failed: 'यह काम नहीं किया। फिर से कोशिश करें।',
    voiceLabel: 'किसकी आवाज़ से',
    voiceOwn: 'किरदार की आवाज़',
    voiceAlice: 'स्पीकर',
    onStation: 'स्पीकर पर बजेगा।',
    onComputer: 'इस कंप्यूटर पर बजेगा।',
    onComputer__mac: 'इस Mac पर बजेगा।',
    saying: 'बोल रहा है…',
    saidHere: 'बोल दिया।',
    noOwnVoiceHere: 'इस कंप्यूटर की अपनी कोई आवाज़ नहीं है। “सेटिंग्स” → “Deevi” में एक चुनें।',
    noOwnVoiceHere__mac: 'इस Mac की अपनी कोई आवाज़ नहीं है। “सेटिंग्स” → “Deevi” में एक चुनें।',
    rowTitle: 'टेक्स्ट बोलें',
    rowSub: 'DuoWave वह बोलेगा जो आप लिखेंगे',
};

export default hi;

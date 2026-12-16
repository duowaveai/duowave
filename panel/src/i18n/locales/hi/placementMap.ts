// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const hi: PartialTranslation<typeof ru> = {
    modelsTitle: 'मॉडल और एजेंट',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'क्लाउड सर्विस',
    alice: 'स्पीकर',
    columnTitle: 'स्पीकर',
    columnSub: 'सुनता और बोलता है',
    computerTitle: 'कंप्यूटर',
    pcOffSub: 'बंद किया जा सकता है',
    pcHelpsSub: 'मदद कर रहा है',
    homeSubPc: 'आपके नेटवर्क पर स्पीकर और कंप्यूटर',
    captionPc: 'सुनने और आवाज़ का काम घर में, कंप्यूटर पर होता है। बाहर सिर्फ़ रिक्वेस्ट का टेक्स्ट जाता है, मॉडल और क्लाउड सर्विस तक।',
    homeSubStation: 'सिर्फ़ स्पीकर, कंप्यूटर के बिना',
    captionStation: 'हब स्पीकर पर ही चलता है। स्पीकर या क्लाउड सुनता और बोलता है, जैसा आप चुनें, और सोचता क्लाउड मॉडल है।',
    homeSubTogether: 'स्पीकर और कंप्यूटर साथ-साथ',
    captionTogether: 'जब तक कंप्यूटर चालू है, वही बोली पहचानता और जवाब बोलता है। बंद होने पर यह काम क्लाउड या स्पीकर करता है, इसलिए स्पीकर कभी चुप नहीं होता।',
    capEar: 'सुनना',
    capVoice: 'आवाज़',
    capConn: 'कनेक्शन',
    silent: 'आवाज़ के जाने की जगह नहीं है: हब कंप्यूटर पर चलता है, और कंप्यूटर सो रहा है।',
    mapLabel: (text: string) => `डायग्राम: आवाज़ कहाँ जाती है। ${text}`,
    zoneHome: 'घर',
    zoneCloud: 'क्लाउड',
    zoneCloudSub: 'इंटरनेट के ज़रिए',
    legendHome: 'घर में ही रहता है',
    legendNet: 'इंटरनेट के ज़रिए',
    legendGateway: 'हब',
    legendSettings: 'सेटिंग्स',
    hears: 'सुनता है',
    thinks: 'सोचता है',
    speaks: 'बोलता है',
};

export default hi;

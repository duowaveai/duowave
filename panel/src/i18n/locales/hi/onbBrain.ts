// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const hi: PartialTranslation<typeof ru> = {
    dwInviteAsk: 'इनविटेशन कोड है?',
    dwInviteLabel: 'इनविटेशन कोड',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'लगाएँ',
    dwInviteWhy: 'इसे साइन इन से पहले डालें: इनविटेशन का तोहफ़ा सिर्फ़ साइट पर आपके सबसे पहले साइन इन पर मिलता है।',
    dwNoCode: 'बिना कोड के कनेक्ट करें',

    keyUnknown: 'इस कुंजी से सर्विस पहचान नहीं पाया। इसे “सेटिंग्स” → “सोच” में जोड़ें, वहाँ सर्विस खुद चुन सकते हैं।',
    keyUnknownNote: 'इस कुंजी से सर्विस पहचान नहीं पाया। इसका पता डालें — कोई भी OpenAI-कंपैटिबल चलेगा।',
    keyUrlLabel: 'सर्विस का पता',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'मॉडल',
    keyModelPlaceholder: 'मॉडल — अगर सर्विस खुद न बताए',
    keyNeedsUrl: 'सर्विस का पता डालें: यह https:// से शुरू होता है।',

    localAgain: 'फिर जाँचें',
    localFoundNote: (model: string) => `${model} जवाब देता है, और सवाल घर से बाहर नहीं जाते। हमने आपके लिए चुना है; बदलना हो तो “सेटिंग्स” → “सोच” में जाएँ।`,
    localFoundBackup: (model: string, title: string) =>
        `${model} जवाब देता है। जब इस कंप्यूटर का मॉडल चुप रहता है, तो सवाल बैकअप “${title}” को इंटरनेट से जाता है। बदलना हो तो “सेटिंग्स” → “सोच” में जाएँ।`,
    localFoundSmart: (model: string, title: string) =>
        `${model} जवाब देता है; मुश्किल सवाल इंटरनेट से “${title}” को जाते हैं। बदलना हो तो “सेटिंग्स” → “सोच” में जाएँ।`,
    noBackup: 'बैकअप नहीं',

    step: {
        waitTitle: (name: string) => `${name} के पेज पर आपका इंतज़ार है`,
        waitNote: 'हमने इसे ब्राउज़र में खोल दिया है। साइन इन करें और “Allow” दबाएँ। यहाँ सब अपने-आप होगा।',
        openAgain: 'फिर खोलें',
        manual: 'अपने-आप वापस नहीं आए?',
        inviteSet: 'इनविटेशन कोड डाल दिया है। तोहफ़ा साइन इन के साथ आएगा।',
        thinks: (model: string) => `${model} सोचता है`,
        connect: 'कनेक्ट करें',
        hearingList: 'क्या सुनता है',
        hearCloud: 'इंटरनेट से',
        keyOfService: (names: string) => (names ? `किसी सर्विस की कुंजी चाहिए: ${names}।` : 'किसी सर्विस की कुंजी चाहिए।'),
        serviceKey: 'सर्विस की कुंजी',
        keyUnknown: 'इस कुंजी से पता नहीं चलता कि यह किसकी है। सर्विस को सेटिंग्स में, “बातचीत” पेज पर कनेक्ट करें।',
        voiceList: 'किस आवाज़ में जवाब मिले',
        voiceDownload: 'चुनने पर डाउनलोड होगी',
        voicesMore: 'और आवाज़ें और आपकी अपनी आवाज़ सेटिंग्स में हैं।',
        voiceDuowaveHead: 'सब्सक्रिप्शन से DuoWave',
        voiceCloudHead: 'इंटरनेट से',
        voiceBy: (service: string) => `${service}, इंटरनेट से`,
        voiceCloud: 'इंटरनेट की आवाज़',
    },
};

export default hi;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const hi: PartialTranslation<typeof ru> = {
    title: 'AI से पूछें',
    aboutStation: 'स्पीकर जैसा ही मॉडल और वही टूल, बस स्पीकर के बिना।',
    aboutComputer: 'आवाज़ वाली वही बातचीत, बस टेक्स्ट में और सभी कनेक्टेड सर्वर के साथ।',
    metaModel: 'मॉडल',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP टूल: ${tools}`,
    unreachable: 'DuoWave जवाब नहीं दे रहा है। फिर से कोशिश करें।',
    questionLabel: 'सवाल',
    placeholder: 'जैसे: आज Todoist में हमारे पास क्या है?',
    ask: 'पूछें',
    restart: 'फिर से शुरू करें',
    introStation:
        'वही पूछें जो आप स्पीकर से पूछते: मॉडल शब्दों में जवाब देगा और, अगर ज़रूरत होगा, तो कनेक्टेड सर्वर के टूल इस्तेमाल करेगा। स्पीकर को दिए जाने वाले कमांड यहाँ नहीं चलते।',
    introComputer:
        'वही पूछें जो आप आवाज़ में पूछते: मॉडल शब्दों में जवाब देगा और, अगर ज़रूरत होगा, तो कनेक्टेड सर्वर के टूल इस्तेमाल करेगा। यह “कहें” बटन वाली वही बातचीत है।',
    firstWord: (seconds: string) => `पहला शब्द ${seconds} सेकंड में`,
    outsideText: 'इंटरनेट से टेक्स्ट',
    waitingServer: 'सर्वर का जवाब इंतज़ार',

    sheet: {
        allow: 'अनुमति दें',
        decline: 'मना करें',
        open: 'खोलें',
        keep: 'Documents में सेव करें',
        details: 'ज़्यादा जानकारी',
        fewer: 'जानकारी छिपाएँ',
        always: 'हमेशा अनुमति है',
        alwaysNote: 'ऐसा स्टेप फिर नहीं पूछेगा।',
        savedHere: 'इस कंप्यूटर पर सेव हुआ',
        savedHere__mac: 'इस Mac पर सेव हुआ',
        allowed: 'अनुमति दी गई',
        declined: 'मना किया गया',
        failed: 'काम नहीं बना',
        noAnswer: 'कोई जवाब नहीं आया',
        later: 'अभी नहीं',
        putOff: 'टाल दिया गया',
        unfold: (head: string) => `खोलें: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'इसकी अनुमति घर पर, DuoWave की विंडो में दी जा सकती है।',
        tapOnly: 'सिर्फ़ टैप से',
        working: 'जवाब भेजा जा रहा है…',
    },
};

export default hi;

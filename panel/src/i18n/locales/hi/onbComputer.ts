// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const hi: PartialTranslation<typeof ru> = {
    mic: {
        check: 'जाँचें',
        stop: 'बस',
        idle: '«जाँचें» दबाइए और दो-चार शब्द बोलिए।',
        listening: 'आपकी आवाज़ आ रही है। कुछ बोलिए। पट्टी दिखाती है कि आप कितनी अच्छी तरह सुनाई दे रहे हैं।',
        heard: 'आप अच्छी तरह सुनाई दे रहे हैं। कहीं कुछ रिकॉर्ड नहीं होता।',
        level: 'आवाज़ का लेवल',
        unavailable: 'माइक्रोफ़ोन यहाँ उपलब्ध नहीं है।',
        output: 'स्पीकर',
        outputSystem: 'सिस्टम जैसे ही',
        listen: 'सुनिए',
        chimed: 'आवाज़ नहीं आई? दूसरे स्पीकर चुनिए।',
    },
    hello: {
        listening: 'सुन रहा है…',
        keyOwn: 'अपनी',
        keyPress: 'कुंजियाँ दबाइए…',
        atTalk: 'बातचीत के लिए',
        atDictation: 'डिक्टेशन के लिए',
        atTalkHint: 'यह कुंजी बातचीत के पास है',
        atDictationHint: 'यह कुंजी डिक्टेशन के पास है',
        heard: 'सुना',
        thought: 'सोचा',
        said: 'कहा',
        pendingHeard: 'पहचान रहा हूँ…',
        pendingThought: 'सोच रहा हूँ…',
        pendingSaid: 'जवाब बोल रहा हूँ…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} सेकंड`,
        allGood: 'सब चल रहा है। कुछ और बोलिए या उदाहरण देखिए।',
        textOnly: 'जवाब टेक्स्ट में आया: आवाज़ अभी तैयार नहीं है।',
        notReady: 'जब तक यह तैयार होता है, आप आगे बढ़ सकते हैं।',
    },
    tools: {
        looking: 'इस कंप्यूटर पर टूल्स ढूँढ रहा हूँ…',
        looking__mac: 'इस Mac पर टूल्स ढूँढ रहा हूँ…',
        pluginRun: 'चलाएँ',
        pluginCancel: 'अभी नहीं',
        pluginRunning: 'चल रहा है…',
        pluginByHand: 'इन्हें खुद टर्मिनल में चलाइए:',
        pluginMoves: 'Claude Code अभी इस कंप्यूटर के दूसरे DuoWave से जुड़ा है। नीचे के कमांड उसे यहाँ ले आएँगे।',
        pluginMoves__mac: 'Claude Code अभी इस Mac के दूसरे DuoWave से जुड़ा है। नीचे के कमांड उसे यहाँ ले आएँगे।',
        copy: 'कॉपी करें',
        copied: 'कॉपी हो गया',
    },
};

export default hi;

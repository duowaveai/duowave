// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/meetings.ts (a person who checked it writes «// checked» here).
// its transcript and its notes.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/meetings';

const pieces = (n: number) => plural(n, { one: 'टुकड़ा', other: 'टुकड़े' });

const hi: PartialTranslation<typeof ru> = {
    reading: 'मीटिंग पढ़ रहे हैं',
    notHere: 'मीटिंग इस कंप्यूटर पर DuoWave ऐप में रिकॉर्ड होती हैं।',

    recordSection: 'रिकॉर्डिंग',
    start: 'रिकॉर्डिंग शुरू करें',
    startSub: 'आपका माइक्रोफ़ोन और कंप्यूटर की आवाज़, यानी कॉल में दूसरे लोग, रिकॉर्ड होते हैं। ट्रांसक्रिप्ट साथ-साथ बनता जाता है।',
    startSubMic: 'आपका माइक्रोफ़ोन रिकॉर्ड होता है। ट्रांसक्रिप्ट साथ-साथ बनता जाता है।',
    stop: 'रोकें',
    recording: 'रिकॉर्ड हो रहा है',
    microphone: (name: string) => `माइक्रोफ़ोन: ${name}`,
    fellBack: 'चुना हुआ माइक्रोफ़ोन नहीं मिला, अपने-आप वाला सुन रहा है।',
    withSystem: 'कंप्यूटर की आवाज़ भी रिकॉर्ड होती है।',
    withoutSystem: 'कंप्यूटर की आवाज़ रिकॉर्ड नहीं होती, सिर्फ़ माइक्रोफ़ोन।',
    finishing: (left: number) => (left > 0 ? `ट्रांसक्रिप्ट पूरा हो रहा है: ${left} ${pieces(left)} बाकी।` : 'मीटिंग सेव हो रही है।'),
    waitingWords: 'शब्द पहचानते ही यहाँ दिखने लगेंगे।',
    missed: (n: number) => `${n} ${pieces(n)} पहचाने नहीं गए। उनकी आवाज़ रिकॉर्डिंग में है।`,
    micStopped: (problem: string) => `माइक्रोफ़ोन सुनना बंद कर दिया: ${problem}`,
    systemStopped: (problem: string) => `कंप्यूटर की आवाज़ रिकॉर्ड होनी बंद हो गई: ${problem}`,
    savingFailed: (problem: string) => `रिकॉर्डिंग डिस्क पर सेव नहीं हो रही: ${problem}`,
    you: 'आप',
    others: 'दूसरे लोग',

    settingsSection: 'कैसे रिकॉर्ड करें',
    systemSound: 'कंप्यूटर की आवाज़',
    systemSoundSub: 'Zoom, Meet, Telegram और दूसरी कॉल में दूसरों की आवाज़ें। इसके बिना सिर्फ़ आपका माइक्रोफ़ोन रिकॉर्ड होता है।',
    systemSoundMac: 'Mac अपनी आवाज़ macOS 14.6 से रिकॉर्ड करता है। इस Mac पर सिर्फ़ माइक्रोफ़ोन रिकॉर्ड होगा।',
    systemSoundLinux: 'Linux पर कंप्यूटर की आवाज़ अभी रिकॉर्ड नहीं होती। सिर्फ़ माइक्रोफ़ोन रिकॉर्ड होगा।',
    systemSoundNo: 'यह कंप्यूटर अपनी आवाज़ रिकॉर्ड नहीं कर सकता। सिर्फ़ माइक्रोफ़ोन रिकॉर्ड होगा।',
    systemSoundAsk: 'पहली बार macOS कंप्यूटर की आवाज़ रिकॉर्ड करने की अनुमति माँगेगा।',
    languageTitle: 'मीटिंग की भाषा',
    languageSub: 'लोग जिस भाषा में बोलते हैं। नोट्स भी उसी में लिखे जाते हैं।',
    hearingTitle: 'क्या पहचानता है',
    hearingNote: 'आवाज़ क्लाउड पर तभी जाती है, जब क्लाउड चुना हो।',
    micTitle: 'माइक्रोफ़ोन',

    notesSection: 'नोट्स',
    templateTitle: 'नोट्स का प्रकार',
    templateSub: 'Thinking मीटिंग को कैसे सजाता है: क्या चर्चा हुई, क्या तय हुआ, कौन क्या करेगा।',
    templates: {
        standard_meeting: 'सामान्य मीटिंग',
        daily_standup: 'डेली स्टैंड-अप',
        project_sync: 'प्रोजेक्ट सिंक',
        retrospective: 'रेट्रोस्पेक्टिव',
        client_call: 'क्लाइंट कॉल',
    },
    notesAtEnd: 'मीटिंग के बाद तुरंत नोट्स',
    notesAtEndSub: 'वरना उन्हें मीटिंग पर “नोट्स बनाएँ” से बनाया जाता है।',
    writer: (model: string) => `नोट्स Thinking लिखता है: ${model}।`,
    writerAny: 'नोट्स Thinking लिखता है।',
    writerCloud: 'यह क्लाउड मॉडल है: नोट्स के लिए ट्रांसक्रिप्ट उसी को जाता है।',
    writerNone: 'नोट्स Thinking लिखता है, और वह अभी सेट अप नहीं है।',
    openModel: '“मॉडल” खोलें',

    listSection: 'रिकॉर्ड की हुई मीटिंग',
    listEmpty: 'अभी कोई मीटिंग नहीं। कॉल शुरू होने पर रिकॉर्डिंग शुरू करें।',
    untitled: (when: string) => `मीटिंग ${when}`,
    minutes: (n: number) => `${n} मिनट`,
    stateCut: 'बीच में रुकी',
    stateRecording: 'रिकॉर्ड हो रही है',
    notesChip: 'नोट्स',
    writingChip: 'नोट्स लिखे जा रहे हैं',
    kept: 'आवाज़, ट्रांसक्रिप्ट और नोट्स इसी कंप्यूटर पर, DuoWave के डेटा फ़ोल्डर में रखे जाते हैं।',

    back: 'मीटिंग',
    notFound: 'ऐसी कोई मीटिंग नहीं है।',
    cut: 'रिकॉर्डिंग बीच में रुक गई: ऐप खत्म होने से पहले बंद हो गया। आख़िरी सेव पॉइंट तक सब सेव है।',
    makeNotes: 'नोट्स बनाएँ',
    remakeNotes: 'फिर से बनाएँ',
    writingNotes: 'नोट्स लिखे जा रहे हैं…',
    noNotes: 'अभी कोई नोट्स नहीं।',
    notesFailed: (problem: string) => `नोट्स नहीं बन पाए: ${problem}`,
    copyNotes: 'कॉपी करें',
    copied: 'कॉपी हो गया',
    transcript: 'ट्रांसक्रिप्ट',
    transcriptEmpty: 'मीटिंग में कोई शब्द नहीं थे।',
    reveal: (mac: boolean) => (mac ? 'Finder में दिखाएँ' : 'फ़ोल्डर में दिखाएँ'),
    remove: 'मीटिंग डिलीट करें',
    removeTitle: 'मीटिंग डिलीट करें?',
    removeText: 'आवाज़, ट्रांसक्रिप्ट और नोट्स इस कंप्यूटर से डिलीट हो जाएँगे। उन्हें वापस नहीं लाया जा सकेगा।',
    removeYes: 'डिलीट करें',
};

export default hi;

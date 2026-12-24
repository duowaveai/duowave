// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const hi: PartialTranslation<typeof ru> = {
    attention: 'एक नज़र डालें',
    hearing: 'सुनना',
    whereHere: 'यहीं',
    whereHelper: 'सहायक',
    whereCloud: 'क्लाउड',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'आवाज़',
    and: 'और',
    // The state on the right
    works: 'काम कर रहा है',
    broken: 'काम नहीं कर रहा',
    notChosen: 'चुना नहीं गया',
    limit: 'लिमिट',
    look: 'ध्यान देना ज़रूरी है',
    preparing: (percent: number | null) => (percent === null ? 'तैयार हो रहा है' : `तैयार हो रहा है, ${percent}%`),
    off: 'बंद है',
    starting: 'शुरू हो रहा है',
    downloading: (percent: number | null) => (percent === null ? 'डाउनलोड हो रहा है' : `डाउनलोड हो रहा है, ${percent}%`),
    stopping: 'बंद हो रहा है',
    failed: 'फेल हो गया',
    paused: '«दोबारा कोशिश करें» का इंतज़ार है',
    notHere: 'इस कंप्यूटर पर नहीं',
    // Hearing
    hearHere: 'इस कंप्यूटर पर बोली पहचानता है',
    hearHereStation: 'स्पीकर खुद बोली पहचानता है',
    hearBy: (name: string) => `«${name}» बोली पहचानता है`,
    hearCloud: (name: string) => (name ? `बोली क्लाउड में पहचानी जाती है, ${name}` : 'बोली क्लाउड में पहचानी जाती है'),
    hearYandex: 'स्पीकर का क्लाउड बोली पहचानता है',
    hearNone: 'अभी कोई बोली नहीं पहचान रहा',
    // Model
    whereHearing: 'बोली कहाँ पहचानी जाती है',
    whereVoice: 'आवाज़ कहाँ से आती है',
    whereModel: 'मॉडल कहाँ सोचता है',
    whereAbout: 'चुना गया डिवाइस तब तक काम करता है जब तक कनेक्टेड है। जब वह नहीं होता, घर क्रम से अगला ले लेता है।',
    whereHome: 'जैसे घर तय करे',
    whereHomeSub: '«डिवाइस» में Turbos के क्रम से',
    whereNow: 'अभी काम कर रहा है',
    whereAway: 'कनेक्टेड नहीं',
    modelAuto: (provider: string) => `${provider}, तेज़ और स्मार्ट मॉडल DuoWave खुद चुनता है`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, तेज़ ${fast}, स्मार्ट ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `${fastProvider} में तेज़, ${smartProvider} में स्मार्ट`,
    modelEnv: (title: string, model: string) => `लॉन्च की सेटिंग्स से: ${title}, ${model}`,
    modelNone: 'अभी कोई मॉडल चुना नहीं गया',
    // Voice
    speakHere: 'इस कंप्यूटर पर ज़ोर से जवाब देता है',
    speakHereStation: 'स्पीकर खुद ज़ोर से जवाब देता है',
    speakBy: (name: string) => `«${name}» ज़ोर से जवाब देता है`,
    speakCloud: (name: string) => (name ? `आवाज़ क्लाउड से आती है, ${name}` : 'आवाज़ क्लाउड से आती है'),
    speakAlice: 'स्पीकर की आवाज़ में जवाब देता है',
    speakNone: 'अभी कोई ज़ोर से जवाब नहीं दे रहा',
    // Agent
    agentBox: 'इस कंप्यूटर पर अपनी Linux मशीन में',
    agentElsewhere: 'इस कंप्यूटर के लिए अभी कोई बिल्ट-इन एजेंट नहीं है। अपना एजेंट आप «एजेंट» पेज पर कनेक्ट कर सकते हैं।',
    // Connections
    connectedNone: 'अभी कुछ भी कनेक्ट नहीं है',
    connectedMore: (names: string, more: number) => `${names} और ${more} और`,
    connectedCount: (n: number) => `${n} कनेक्टेड`,
    connectedZero: 'कोई नहीं',
    // Devices
    count: (n: number) => (['एक', 'दो', 'तीन', 'चार'][n - 1] ?? String(n)),
    hears: 'सुनता है',
    thinks: 'सोचता है',
    speaks: 'बोलता है',
    thisComputer: 'यह कंप्यूटर',
    offline: (n: number) => `कनेक्टेड नहीं: ${n}`,
    // This computer
    launchAtLogin: 'साइन इन करते ही शुरू करें',
    launchAtLoginSub: 'DuoWave कंप्यूटर के साथ शुरू होता है और बैकग्राउंड में काम करता है।',
    keepAwake: 'कंप्यूटर को सोने न दें',
    keepAwakeSub: 'आपके न होने पर भी एजेंट काम पूरा करता है। स्क्रीन बंद हो सकती है।',
};

export default hi;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const hi: PartialTranslation<typeof ru> = {
    attention: 'एक नज़र डालें',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'काम नहीं कर रहा',
    notChosen: 'चुना नहीं गया',
    limit: 'लिमिट',
    look: 'ध्यान देना ज़रूरी है',
    preparing: (percent: number | null) => (percent === null ? 'तैयार हो रहा है' : `तैयार हो रहा है, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'बोली कहाँ पहचानी जाती है',
    whereVoice: 'आवाज़ कहाँ से आती है',
    whereModel: 'मॉडल कहाँ सोचता है',
    whereAbout: 'चुना गया डिवाइस तब तक काम करता है जब तक कनेक्टेड है। जब वह नहीं होता, घर क्रम से अगला ले लेता है।',
    whereHome: 'जैसे घर तय करे',
    whereHomeSub: '«डिवाइस» में Turbos के क्रम से',
    whereNow: 'अभी काम कर रहा है',
    whereAway: 'कनेक्टेड नहीं',
    // Voice
    // Agent
    // Connections
    nobody: 'कोई नहीं',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'मॉडल DuoWave चुनता है',
    modelPair: (fast: string, smart: string) => `तेज़: ${fast}, स्मार्ट: ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'अभी कुछ भी कनेक्ट नहीं है',
    connectedMore: (names: string, more: number) => `${names} और ${more} और`,
    // Devices
    // This computer
    launchAtLogin: 'साइन इन करते ही शुरू करें',
    launchAtLoginSub: 'DuoWave कंप्यूटर के साथ शुरू होता है और बैकग्राउंड में काम करता है।',
    launchAtLoginSub__mac: 'DuoWave Mac के साथ शुरू होता है और बैकग्राउंड में काम करता है।',
    keepAwake: 'कंप्यूटर को सोने न दें',
    keepAwake__mac: 'Mac को सोने न दें',
    keepAwakeSub: 'आपके न होने पर भी एजेंट काम पूरा करता है। स्क्रीन बंद हो सकती है।',
};

export default hi;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
// (screens/set/features.tsx, screens/dictation.tsx, meetings.tsx, touch.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'बोलें, और टेक्स्ट वहीं आ जाता है जहाँ कर्सर है।',
    meetings: 'कॉल रिकॉर्ड करता है और लिखता है कि क्या तय हुआ।',
    touch: 'आपके कहने पर स्क्रीन पर क्लिक और टाइप करता है।',
    recordings: (n: number): string => (n > 0 ? `रिकॉर्डिंग: ${n}` : 'अभी कोई रिकॉर्डिंग नहीं'),
    needsAccess: 'अनुमति चाहिए',
    unfit: 'इस कंप्यूटर के लिए नहीं',
    apps: 'अपनी सेटिंग्स वाले ऐप',

    // What a feature hears with
    auto: 'ऑटोमैटिक',
    thisComputer: 'इस कंप्यूटर पर',
    openPage: (page: string) => `“${page}” खोलें`,

    // Dictation
    moreDictation: 'भाषा, बोली की पहचान, माइक्रोफ़ोन, साउंड, टेक्स्ट इनपुट',
    hearing: 'सुनना',
    sound: 'साउंड',
    input: 'इनपुट',

    // Meeting notes
    moreMeetings: 'कंप्यूटर की आवाज़, भाषा, माइक्रोफ़ोन, नोट्स का प्रकार',
    recent: 'हाल की',
    all: (n: number) => `सभी ${n}`,
    fewer: 'कम दिखाएँ',
    transcriptAndNotes: 'ट्रांसक्रिप्ट और नोट्स',

    // ScreenWave
    moreTouch: 'कौन बुला सकता है, फ़ोन, ऐप के लिए नोट',
    touchKey: 'इसे दबाएँ और बताएँ कि क्या करना है।',
    change: 'बदलें',
    choose: 'चुनें',
    works: 'यह कैसे काम करता है',
    touchHearing: 'सुनना',
    touchHearingSub: 'कमांड वही सुनता है जो बातचीत में आपको सुनता है।',
    touchVoice: 'जवाब की आवाज़',
    touchVoiceSub: 'वही, जिसमें Deevi जवाब देता है।',
};

export default words;

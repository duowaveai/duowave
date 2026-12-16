// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const hi: PartialTranslation<typeof ru> = {
    title: 'क्लाउड आवाज़ें',
    forApps: 'ऐप्स के लिए',
    intro: 'ऐप अपनी लाइनें कंप्यूटर की आवाज़ों से बोलते हैं, और कुंजी होने पर क्लाउड आवाज़ों से भी। लाइनों का टेक्स्ट प्रोवाइडर को जाता है और आपका प्लान खर्च होता है, इसलिए हर ऐप पहले आपका «हाँ» पूछता है.',
    keySet: (hint: string) => `कुंजी …${hint}`,
    noKey: 'कोई कुंजी नहीं',
    cloud: 'क्लाउड',
    paid: 'पेड',
    connected: 'कनेक्टेड',
    check: 'जाँचें',
    works: (voices: number) => `यह काम कर रहा है. आवाज़ें: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${limit} ${unit} में से ${left} बचे हैं${tier ? `, प्लान ${tier}` : ''}`,
    newKey: 'नई कुंजी',
    keyOf: (title: string) => `${title} की कुंजी`,
    save: 'सेव करें',
    removeKey: 'कुंजी हटाएँ',
    whereKey: 'कुंजी कहाँ से मिलेगी',
    keyByPeople: 'कनेक्शन का अधिकार रखने वाला व्यक्ति ही कुंजी पेस्ट करे.',
    removeTitle: (title: string) => `${title} की कुंजी हटाएँ?`,
    removeText: 'ऐप इसकी आवाज़ों से बोलना बंद कर देंगे.',
    remove: 'हटाएँ',
    removed: 'कुंजी हटा दी गई.',
};

export default hi;

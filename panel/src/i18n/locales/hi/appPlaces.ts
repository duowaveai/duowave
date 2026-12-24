// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/appPlaces.ts (a person who checked it writes «// checked» here).
// «More», the setup of the places. How many are in sight is decided in shell/app-places.ts (SIDE_ROWS, DOCK_WIDE,
// DOCK_NARROW): the numbers in words are the same.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/appPlaces';

const words: PartialTranslation<typeof ru> = {
    more: 'और',
    moreCount: (n: number) => `${n} और`,
    moreApps: 'और ऐप',
    fold: 'कम दिखाएँ',
    pageComes: 'ऐप लोड हो रहा है',
    pageAway: 'हब जवाब नहीं दे रहा है। उसके लौटने पर पेज खुल जाएगा।',
    title: 'मेनू में ऐप',
    setup: 'बाईं ओर और नीचे क्या दिखे',
    tune: 'कस्टमाइज़ करें',
    side: 'बाईं ओर',
    dock: 'नीचे',
    inSide: (app: string) => `${app}, बाईं ओर`,
    inDock: (app: string) => `${app}, नीचे`,
    drag: 'क्रम बदलने के लिए खींचें',
    move: (app: string) => `${app}: ऊपर और नीचे के तीरों से जगह बदलें`,
    moved: (app: string, at: number, of: number) => `${app}: ${of} में से ${at} नंबर पर`,
    under: '“और” में',
    sideNote: 'छह से ज़्यादा ऐप होने पर पहले पाँच दिखते हैं, बाकी खोलने पर दिखते हैं।',
    dockNote: (n: number) => `इस स्क्रीन पर नीचे ${n} ऐप आते हैं। इससे ज़्यादा चुनने पर आख़िरी बटन “और” बन जाता है।`,
    dockEverywhere: 'कंप्यूटर पर चार और फ़ोन पर दो ऐप आते हैं। बाकी “और” में चले जाते हैं।',
    appsCome: 'ऐप लोड हो रहे हैं',
    away: 'हब जवाब नहीं दे रहा है। उसके लौटने पर आप मेनू सेट कर सकेंगे।',
    none: 'जिन ऐप का अपना पेज है, वे यहाँ दिखेंगे।',
    newApps: 'नए ऐप',
    after: 'इंस्टॉल के बाद ऐप कहाँ रखें',
    afterAbout: 'सिर्फ़ वे ऐप जिनका अपना पेज है',
    afterAsks: 'जहाँ ऐप कहे',
    afterSide: 'बाईं ओर',
    afterNone: 'कहीं नहीं',
    where: 'कहाँ दिखाएँ',
    whereSide: 'बाईं ओर की सूची में',
    whereDock: 'नीचे',
    whole: 'मेनू के सभी ऐप',
    news: (n: number) => `${n} ${plural(n, { one: 'नया', other: 'नए' })}`,
    hasNews: 'कुछ नया है',
    showNews: 'संख्या दिखाएँ',
    showNewsAbout: 'ऐप में कितना नया है',
    newsOf: (app: string) => `${app}, नई चीज़ों की संख्या`,
};

export default words;

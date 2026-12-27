// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'निशान लगाएँ',
    ready: 'हो गया',
    title: 'निशान',
    startOn: (title) => `“${title}” में निशान लगाएँ`,
    empty: 'फ़ाइल में जगह दिखाएँ और लिखें कि वहाँ क्या करना है। निशान यहाँ जमा होंगे।',
    none: 'कोई निशान नहीं।',
    waiting: 'अभी भेजे नहीं गए',
    sent: 'भेजे गए',
    count: (count) => `${count} ${plural(count, { one: 'निशान', other: 'निशान' })}`,
    inFiles: (count) => `${count} ${plural(count, { one: 'फ़ाइल', other: 'फ़ाइलों' })} में`,
    send: 'भेजें',
    sendAll: 'सब भेजें',
    toList: 'सूची में जोड़ें',
    drop: (n) => `निशान ${n} हटाएँ`,
    more: (count) => `${count} और`,

    // The place.
    mark: (n, words) => (words ? `निशान ${n}: ${words}` : `निशान ${n}`),
    fresh: 'नया निशान',
    page: (page) => `पेज ${page}`,
    cell: (cell) => `सेल ${cell}`,
    cells: (from, to) => `सेल ${from}–${to}`,
    part: 'पेज का एक हिस्सा',
    whole: 'पूरी फ़ाइल',
    all: 'पूरी',
    answerOf: (n) => `सवाल ${n} का जवाब`,
    secondOrWhole: 'यह सेकंड या पूरी फ़ाइल',
    unpick: 'जगह हटाएँ',

    // The line.
    show: {
        picture: 'फ़ोटो में जगह पर टैप करें',
        first: 'पेज पर जगह पर टैप करें',
        pdf: 'पेज पर जगह पर टैप करें',
        page: 'पेज पर जगह पर टैप करें',
        text: 'शब्द या पैराग्राफ़ चुनें',
        markdown: 'शब्द या पैराग्राफ़ चुनें',
        document: 'शब्द या पैराग्राफ़ चुनें',
        message: 'शब्द या पैराग्राफ़ चुनें',
        table: 'सेल पर टैप करें',
        film: 'फ़्रेम पर टैप करें या लिखें',
        sound: 'ट्रैक पर खींचें',
    },
    here: 'यहाँ क्या बदलना है?',
    toWhole: 'पूरी फ़ाइल के साथ क्या करना है?',
    change: 'निशान बदलें',
    answer: 'आपका जवाब',
    noRoom: {
        many: 'एक बार में 50 से ज़्यादा निशान नहीं जाते। इन्हें भेजें और नई सूची शुरू करें।',
        long: 'एक निशान के लिए बहुत लंबा है, 1000 अक्षर तक आते हैं।',
        all: 'निशानों में पहले से बहुत ज़्यादा टेक्स्ट है। इन्हें भेजें और नई सूची शुरू करें।',
    },

    // The track of a film or a sound.
    play: 'चलाएँ',
    pause: 'रोकें',
    track: 'समय',

    // The task that makes them.
    doing: 'बदलाव हो रहे हैं',

    // What became of it.
    states: { wait: 'इंतज़ार में', done: 'हो गया', asks: 'जवाब चाहिए', left: 'नहीं हुआ', said: 'जवाब चैट में है' },
    was: 'पहले',
    became: 'बाद में',
    compare: 'वर्ज़न की तुलना करें',
};

export default words;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

import { plural } from '../../format';

const WILL: Record<number, string> = { 2: 'दो डिवाइस अपडेट होंगे', 3: 'तीन डिवाइस अपडेट होंगे', 4: 'चार डिवाइस अपडेट होंगे' };

export default {
    lead: 'किस डिवाइस पर कौन-सा वर्ज़न है।',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `वर्ज़न ${version} आ गया है`,
    urgent: (version: string) => `अर्जेंट अपडेट ${version}`,
    will: (names: string, several: boolean) => (several ? `अपडेट होंगे: ${names}` : `अपडेट होगा: ${names}`),
    willCount: (n: number) => WILL[n] ?? `${n} डिवाइस ${plural(n, { one: 'अपडेट होगा', other: 'अपडेट होंगे' })}`,
    now: (version: string) => `अभी ${version} है`,
    whatsNew: 'नया क्या है',
    whatsNewIn: (version: string) => `${version} में नया क्या है`,
    whatsNewHere: 'इस वर्ज़न में नया क्या है',
    all: 'सब अपडेट करें',
    one: 'अपडेट करें',
    onlyOwner: 'सिर्फ़ मालिक अपडेट कर सकता है।',
    urgentAuto: 'इसमें एक ज़रूरी चीज़ ठीक की गई है। DuoWave इसे एक घंटे के अंदर खुद इंस्टॉल कर लेगा, या आप इसे अभी इंस्टॉल कर सकते हैं।',
    urgentManual: 'इसमें एक ज़रूरी चीज़ ठीक की गई है। इसे जल्द से जल्द इंस्टॉल करें।',

    // An update goes
    goes: (version: string) => `${version} इंस्टॉल हो रहा है`,
    doneOf: (done: number, total: number) => `${total} में से ${done}`,
    left: { mac: 'सिर्फ़ Mac बाकी है', computer: 'सिर्फ़ कंप्यूटर बाकी है', speaker: 'सिर्फ़ स्पीकर बाकी है' },
    inTurn: 'डिवाइस बारी-बारी से अपडेट हो रहे हैं',

    // Everything is fresh
    fresh: 'सब कुछ अप-टू-डेट है',
    version: (version: string) => `वर्ज़न ${version}`,
    newest: (checked: string) => `इससे नया वर्ज़न नहीं है। ${checked}`,
    checkedToday: (time: string) => `आज ${time} बजे जाँचा गया`,
    checkedYesterday: (time: string) => `कल ${time} बजे जाँचा गया`,
    checkedOn: (day: string, time: string) => `${day} को ${time} बजे जाँचा गया`,
    checking: 'नए वर्ज़न की जाँच हो रही है',
    check: 'जाँचें',
    notRead: 'नए वर्ज़न का पता नहीं चल पाया',
    notReadYet: 'नए वर्ज़न की जाँच अभी तक नहीं हुई',
    noFeed: 'यहाँ नए वर्ज़न की जाँच नहीं होती',
    noFeedSub: 'यह तय नहीं है कि उन्हें कहाँ से लेना है।',

    // The computer sleeps
    asleep: (name: string) => `${name} सो रहा है`,
    speakerWaits: 'स्पीकर अपडेट होने के लिए इसका इंतज़ार कर रहा है।',
    later: 'इसके जागने पर अपडेट अपने आप शुरू हो जाएगा।',
    itself: 'जागने पर यह अपडेट हो जाएगा।',
    wake: { mac: 'Mac को जगाएँ', computer: 'कंप्यूटर को जगाएँ' },
    waking: 'जगा रहा हूँ…',
    notWoke: { mac: 'Mac नहीं जगा। उसके ऑनलाइन आने पर अपडेट अपने आप शुरू हो जाएगा।', computer: 'कंप्यूटर नहीं जगा। उसके ऑनलाइन आने पर अपडेट अपने आप शुरू हो जाएगा।' },
    whenAwake: 'जागने पर अपडेट करें',
    callOff: 'रद्द करें',

    // It did not go in
    failed: 'नया वर्ज़न इंस्टॉल नहीं हुआ',
    retry: 'फिर से कोशिश करें',

    // Only by hand
    byHand: 'इसे यहाँ से इंस्टॉल नहीं किया जा सकता। क्या करना है, यह डिवाइस के पास लिखा है।',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'डिवाइस क्रम से',
    devices: 'डिवाइस',
    fromTo: (from: string, to: string) => `${from} से ${to} पर`,
    only: { itself: 'नया वर्ज़न डाउनलोड करेगा', mac: 'Mac से नया वर्ज़न लेगा', computer: 'कंप्यूटर से नया वर्ज़न लेगा' },
    first: { itself: 'पहला, नया वर्ज़न डाउनलोड करेगा', speaker: 'पहला, नया वर्ज़न डाउनलोड करेगा', mac: 'पहला, Mac से नया वर्ज़न लेगा', computer: 'पहला, कंप्यूटर से नया वर्ज़न लेगा' },
    next: { itself: 'अगला, नया वर्ज़न डाउनलोड करेगा', mac: 'अगला, Mac से नया वर्ज़न लेगा', computer: 'अगला, कंप्यूटर से नया वर्ज़न लेगा' },
    short: { first: 'पहला', firstSpeaker: 'पहला', next: 'अगला' },
    waits: 'अपनी बारी का इंतज़ार कर रहा है',
    waitsFor: { mac: 'Mac का इंतज़ार कर रहा है', computer: 'कंप्यूटर का इंतज़ार कर रहा है' },
    downloads: 'नया वर्ज़न डाउनलोड कर रहा है',
    sends: { mac: 'Mac इसे नया वर्ज़न भेज रहा है', computer: 'कंप्यूटर इसे नया वर्ज़न भेज रहा है' },
    installs: 'नया वर्ज़न इंस्टॉल कर रहा है',
    restarts: 'रीस्टार्ट हो रहा है',
    tries: 'नया वर्ज़न आज़मा रहा है',
    done: 'हो गया',
    sleeps: 'सो रहा है',
    sleepsLater: 'सो रहा है, जागने पर अपडेट होगा',
    unknown: 'ऑफ़लाइन',

    // Under the list
    willRestart: 'अपडेट के दौरान DuoWave रीस्टार्ट होगा।',
    willRestartEach: 'अपडेट के दौरान हर डिवाइस पर DuoWave रीस्टार्ट होगा।',
    keepOn: { mac: 'जब तक अपडेट चल रहा है, Mac को बंद न करें।', computer: 'जब तक अपडेट चल रहा है, कंप्यूटर को बंद न करें।' },
    goesBack: (version: string) => `अगर नया वर्ज़न स्पीकर पर शुरू नहीं हुआ, तो स्पीकर खुद ${version} पर लौट आएगा।`,
    whyFirst: { mac: 'स्पीकर को नया वर्ज़न Mac देता है, इसलिए पहले Mac अपडेट होगा।', computer: 'स्पीकर को नया वर्ज़न कंप्यूटर देता है, इसलिए पहले कंप्यूटर अपडेट होगा।' },
    phoneApp: (store: string) => `फ़ोन का ऐप ${store} से अपडेट होता है।`,
    trialTrying: (version: string, until: string) => `स्पीकर ${until} तक वर्ज़न ${version} आज़मा रहा है। अगर यह शुरू नहीं हुआ, तो स्पीकर खुद पिछले वर्ज़न पर लौट आएगा।`,
    trialWaiting: 'नया वर्ज़न ट्रायल में पास हो गया। स्पीकर के चुप होने पर DuoWave कुछ सेकंड के लिए रीस्टार्ट होगा।',
    trialStuck: (version: string, why: string) => `वर्ज़न ${version} काम कर रहा है, लेकिन स्पीकर पर सेव नहीं हुआ। ${why}`,
    trialAppsPaused: 'ट्रायल के दौरान स्पीकर के ऐप बंद हैं, बाद में वे अपने आप चालू हो जाएँगे।',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'अभी जाँचना', auto: 'स्पीकर को अपने आप अपडेट करना', alone: { mac: 'स्पीकर को Mac के बिना अपडेट करना', computer: 'स्पीकर को कंप्यूटर के बिना अपडेट करना' }, notes: 'इस वर्ज़न में नया क्या है' },
    checkNow: 'अभी जाँचें',
    auto: 'स्पीकर अपने आप अपडेट करें',
    autoSub: { mac: 'अपडेट होने के बाद Mac खुद स्पीकर को नया वर्ज़न दे देगा', computer: 'अपडेट होने के बाद कंप्यूटर खुद स्पीकर को नया वर्ज़न दे देगा' },
    alone: { mac: 'Mac के बिना स्पीकर अपडेट करें', computer: 'कंप्यूटर के बिना स्पीकर अपडेट करें' },
    aloneSub: 'स्पीकर नया वर्ज़न खुद डाउनलोड करेगा',
    aloneTitle: { mac: 'Mac के बिना स्पीकर अपडेट करें?', computer: 'कंप्यूटर के बिना स्पीकर अपडेट करें?' },
    aloneText: {
        mac: 'आम तौर पर स्पीकर को नया वर्ज़न Mac देता है। उसके बिना स्पीकर नया वर्ज़न खुद डाउनलोड करेगा, उसका सिग्नेचर जाँचेगा और उसे आज़माएगा। अगर नया वर्ज़न शुरू नहीं हुआ, तो स्पीकर पिछले वर्ज़न पर लौट आएगा। जब Mac ऑनलाइन हो, तब उस पर भी DuoWave अपडेट करें।',
        computer: 'आम तौर पर स्पीकर को नया वर्ज़न कंप्यूटर देता है। उसके बिना स्पीकर नया वर्ज़न खुद डाउनलोड करेगा, उसका सिग्नेचर जाँचेगा और उसे आज़माएगा। अगर नया वर्ज़न शुरू नहीं हुआ, तो स्पीकर पिछले वर्ज़न पर लौट आएगा। जब कंप्यूटर ऑनलाइन हो, तब उस पर भी DuoWave अपडेट करें।',
    },

    // The strip over a place
    strip: 'DuoWave का नया वर्ज़न',
    about: (name: string, what: string) => `${name}: ${what}`,
    open: 'ज़्यादा जानकारी',
    hide: 'अगले वर्ज़न तक छिपाएँ',
};

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'सभी डिवाइस पर एक साथ लागू',
    asleep: { mac: 'Mac के जागने पर लागू होगा', computer: 'कंप्यूटर के जागने पर लागू होगा' },
    screens: 'आपकी सभी स्क्रीन पर लागू',
    each: 'हर डिवाइस पर अलग-अलग लागू',
    own: {
        mac: 'सिर्फ़ इस Mac पर लागू',
        computer: 'सिर्फ़ इस कंप्यूटर पर लागू',
        speaker: 'सिर्फ़ इस स्पीकर पर लागू',
        phone: 'सिर्फ़ इस फ़ोन पर लागू',
        browser: 'सिर्फ़ इस ब्राउज़र पर लागू',
    },
    far: {
        mac: 'सिर्फ़ उसी Mac पर बदला जा सकता है',
        computer: 'सिर्फ़ उसी कंप्यूटर पर बदला जा सकता है',
        phone: 'सिर्फ़ उसी फ़ोन पर बदला जा सकता है',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'क्या बदलेगा',
    when: 'कब',
    who: 'कौन बदल सकता है',
    kept: 'कहाँ रखा जाता है',
    whatOnly: (name: string) => `सिर्फ़ ${name}`,
    whatBrowser: 'सिर्फ़ यह ब्राउज़र',
    whatScreens: 'आपकी सभी स्क्रीन। घर के दूसरे लोगों की अपनी-अपनी हैं',
    whatEach: 'वह डिवाइस जिसका पेज आप खोलेंगे',
    whenOnce: 'तुरंत',
    whenAwake: 'तुरंत। अगर डिवाइस सो रहा है, तो उसके जागने पर',
    whenWakes: { mac: 'Mac के जागने पर। तब तक हब आपकी पसंद याद रखता है', computer: 'कंप्यूटर के जागने पर। तब तक हब आपकी पसंद याद रखता है' },
    whoOwner: 'मालिक, किसी भी डिवाइस से',
    whoYou: 'आप, किसी भी डिवाइस से',
    whoHere: {
        mac: 'आप, उसी Mac पर',
        computer: 'आप, उसी कंप्यूटर पर',
        phone: 'आप, उसी फ़ोन पर',
        browser: 'आप, उसी ब्राउज़र में',
    },
    whoEach: 'अपने कंप्यूटर और फ़ोन के लिए आप, स्पीकर के लिए मालिक',
    keptHub: 'हब पर',
    keptHubOn: (name: string) => `हब पर, जो अभी ${name} है`,
    keptHere: {
        mac: 'इस Mac पर',
        computer: 'इस कंप्यूटर पर',
        phone: 'इस फ़ोन पर',
        browser: 'इस ब्राउज़र में',
    },
    keptFar: {
        mac: 'उसी Mac पर',
        computer: 'उसी कंप्यूटर पर',
        phone: 'उसी फ़ोन पर',
    },
    keptEach: 'उसी डिवाइस पर, स्पीकर के लिए हब पर',

    // The list of the settings
    groupAll: 'सभी डिवाइस के लिए साझा',
    groupDevices: 'डिवाइस',
    add: 'जोड़ें',
    // The search: an app that keeps settings of its own
    apps: 'ऐप',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'हब',
    lines: {
        here: {
            mac: 'यह Mac',
            computer: 'यह कंप्यूटर',
            speaker: 'यह स्पीकर',
            phone: 'यह फ़ोन',
        },
        hereHub: { mac: 'यह Mac, हब', computer: 'यह कंप्यूटर, हब' },
        hereHelps: { mac: 'यह Mac, हब की मदद करता है', computer: 'यह कंप्यूटर, हब की मदद करता है' },
        farHub: 'हब, सेटिंग्स रखता है',
        farHelps: 'Turbo, हब की मदद करता है',
        farPhone: 'चैट, आवाज़ और सेटिंग्स',
        hears: 'सुनता है और जवाब देता है',
        relay: 'किसी भी नेटवर्क से पैनल खोलता है',
    },
    // The dot of a device that sleeps or does not answer
    away: 'ऑफ़लाइन',
    online: 'ऑनलाइन',
};

export default words;

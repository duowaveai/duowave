// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'स्टेप', other: 'स्टेप' });

const hi: PartialTranslation<typeof ru> = {
    reading: 'पढ़ रहा है…',
    notHere: 'स्क्रीन कंट्रोल Apple silicon वाले Mac पर DuoWave ऐप में काम करता है।',

    // Model
    modelSection: 'मॉडल',
    modelTitle: 'Dexter-1',
    phaseOff: 'बंद',
    phaseMissing: 'डाउनलोड नहीं हुआ',
    phaseInstalling: 'डाउनलोड हो रहा है',
    phaseReady: 'डाउनलोड हो गया, कमांड तक सो रहा है',
    onDisk: (size: string) => `डिस्क पर ${size}`,
    phaseStarting: 'शुरू हो रहा है',
    phaseRunning: 'चल रहा है',
    sleepTitle: 'मॉडल सो जाता है',
    sleepSub: 'सोता हुआ मॉडल लगभग 4.2 GB मेमोरी छोड़ देता है; सुन्ने के बाद पहली कमांड को शुरू होने तक इंतज़ार करना पड़ता है, एक मिनट तक।',
    sleepNeverSub: 'मॉडल कभी नहीं सोता और लगभग 4.2 GB मेमोरी पकड़े रहता है, इसलिए कमांड तुरंत शुरू होती हैं।',
    sleepAfter: (minutes: number) => (minutes < 60 ? `${minutes} मिनट बिना कमांड के बाद` : `${minutes / 60} घंटे बिना कमांड के बाद`),
    sleepNever: 'कभी नहीं',
    phaseFailed: 'शुरू नहीं हुआ',
    download: (size: string) => `डाउनलोड करें, ${size}`,
    phaseOutdated: 'नया वर्ज़न आ गया है',
    update: (size: string) => `अपडेट करें, ${size}`,
    updateNote: (size: string) => `Dexter का नया वर्ज़न आ गया है। मॉडल पहले से डिस्क पर है: सिर्फ़ उसके प्रोग्राम उतरेंगे, ${size}।`,
    cancel: 'रद्द करें',
    retry: 'फिर से कोशिश करें',
    stepChecking: 'कंप्यूटर जाँच रहा है',
    stepServer: "Dexter सर्वर का एनवायरनमेंट बना रहा है",
    stepClient: "Dexter क्लाइंट का एनवायरनमेंट बना रहा है",
    stepModel: (got: string, total: string) => `मॉडल डाउनलोड हो रहा है: ${total} में से ${got}`,
    stepVerifying: 'फ़ाइलें जाँच रहा है',
    downloadNote: (size: string) =>
        `सिर्फ़ Dexter-1 और उसका एनवायरनमेंट उतरता है, ${size}। सुनने, आवाज़ और सोचने के लिए वही मॉडल हैं जो DuoWave में पहले से चुने हैं। काम करते समय मॉडल लगभग 4.2 GB मेमोरी लेता है; बिना कमांड के वह सो जाता है, कब — यह नीचे चुना जाता है।`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB मेमोरी`,
    machineChip: 'Mac',
    checkAgain: 'फिर से जाँचें',
    notThisMac: 'इस कंप्यूटर पर नहीं: स्क्रीन कंट्रोल के लिए Apple silicon वाला Mac चाहिए।',
    lowMemory: 'मेमोरी कम है: 8 GB या ज़्यादा चाहिए।',
    tightOn: 'फिर भी चालू करें',
    tightText: (memory: number) => `मेमोरी कम है, ${memory} GB: स्क्रीन कंट्रोल शुरू हो जाएगा, लेकिन बाक़ी प्रोग्रामों को दिक्कत होगी।`,
    paused: 'Dexter सर्वर पाँच मिनट में तीन बार बंद हुआ और इंतज़ार कर रहा है।',
    remove: 'मॉडल हटाएँ',
    removeAsk: 'Dexter-1 मॉडल हटाएँ?',
    removeText: 'मॉडल और उसका एनवायरनमेंट हट जाएगा। वापस लाने का तरीक़ा सिर्फ़ नया डाउनलोड है।',

    // Permissions
    permissionsSection: 'macOS की अनुमतियाँ',
    accessibility: 'Accessibility',
    accessibilitySub: 'दूसरे प्रोग्रामों में क्लिक और टाइप करना।',
    screen: 'Screen Recording',
    screenSub: 'यह देखने के लिए कि कहाँ क्लिक करना है, स्क्रीन देखना।',
    allowed: 'अनुमति है',
    allow: 'अनुमति दें',
    permissionHint: 'अगर सिस्टम ने नहीं पूछा, तो खुले हुए System Settings में DuoWave चालू करें। Screen Recording शायद DuoWave के दोबारा शुरू होने के बाद ही काम करे।',

    // Shared with DuoWave
    sharedSection: 'DuoWave से साझा',
    thinkingTitle: 'स्क्रीन के लिए सोच',
    thinkingNone: 'कोई मॉडल नहीं चुना: «मॉडल» में एक चुनें।',
    online: 'इंटरनेट पर',
    noPictures: 'यह मॉडल तस्वीरें नहीं देख सकता। स्क्रीन कंट्रोल के लिए ऐसा मॉडल चाहिए जो देख सके।',
    hearingVoice: 'सुनने और जवाब की आवाज़',
    hearingVoiceSub: 'वही जो «आवाज़ और सुनना» में हैं।',
    open: 'खोलें',

    // How to call it
    callSection: 'कैसे बुलाएँ',
    keyTitle: 'इसकी अपनी कुंजी',
    keySub: 'इसे दबाकर रखें और बोलें: वाक्य तुरंत स्क्रीन के लिए कमांड बन जाता है।',
    keyChange: 'बदलें',
    keyTaken: 'यह कुंजी कोई दूसरा प्रोग्राम पकड़े हुए है: दूसरी चुनें।',
    keyUnreadable: 'यह कुंजी जैसा नहीं लगता: दूसरी चुनें।',
    voiceTitle: 'आवाज़ से',
    voiceSub: '«कंप्यूटर पर» से शुरू करें: «कंप्यूटर पर, Notes खोलो»। या «आवाज़ से कंट्रोल» दबाएँ: हर वाक्य कमांड बन जाएगा, जब तक आप «बस» न कहें।',
    listen: 'आवाज़ से कंट्रोल',
    listeningTitle: 'कमांड सुन रहा है',
    listeningSub: 'हर वाक्य स्क्रीन के लिए कमांड है। ख़त्म करने के लिए «बस» कहें या बटन दबाएँ।',
    listenStop: 'बस',
    listenOnTitle: 'कमांड के बाद भी सुनते रहें',
    listenOnSub: 'आवाज़ से कमांड देने के बाद माइक्रोफ़ोन चालू रहता है। जब तक स्क्रीन काम कर रही है, आप उसे सुधार सकते हैं, «क्या कर रहे हो?» पूछ सकते हैं या «फिर …» कह सकते हैं। ख़त्म करने के लिए «बस» कहें।',
    aloudTitle: 'आवाज़ में जवाब दें',
    aloudSub: 'स्क्रीन अपने जवाब बोलकर देती है। बंद करने पर जवाब आइलैंड पर दिखते हैं, और काम पूरा होने पर एक सूचना आती है।',
    commandTitle: 'या लिखें',
    commandPlaceholder: 'जैसे: Notes खोलो और «ब्रेड ख़रीदना है» नोट बनाओ',
    commandGo: 'करो',
    commandTry: 'बिना दबाए आज़माएँ',
    commandTryHint: 'असली स्क्रीन पर एक स्टेप: मॉडल जो दबाता, वह स्क्रीन पर दिखेगा, कुछ नहीं दबेगा',

    // Safety
    safetySection: 'सुरक्षा',
    mayTitle: 'स्क्रीन पर क्या चलेगा',
    maySub: 'भेजना, ख़रीदना या डिलीट करना: सिर्फ़ आपके «हाँ» से।',
    whoTitle: 'कौन आवाज़ से बुला सकता है',
    whoValue: 'सिर्फ़ आप',
    whoStations: 'आप और घर के स्पीकर',
    whoSub: 'इस Mac से: अपनी कुंजी, बटन और «कंप्यूटर पर …» शब्दों से। स्पीकर से नहीं।',
    whoStationsSub: 'इस Mac और घर के स्पीकर से: «Alice, कंप्यूटर पर …»।',
    whoStationsWarn: 'आवाज़ें अभी अलग नहीं पहचानी जातीं: स्पीकर के पास कोई भी स्क्रीन को कमांड दे सकता है।',
    phonesTitle: 'फ़ोन',
    phonesSub: 'घर के फ़ोन से स्क्रीन को आवाज़ के कमांड, घर पर और बाहर। भेजना, ख़रीदना या डिलीट करना सिर्फ़ इसी Mac पर।',

    // A work acts
    actingTitle: 'DuoWave स्क्रीन कंट्रोल कर रहा है',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} हो गए` : line),
    actingStarted: 'शुरू हो रहा है',
    stop: 'रोकें',
    escapeHint: 'Escape या आपका माउस भी इसे रोकता है।',

    // The rights sheet
    rightAct: 'क्लिक और टाइप',
    rightActSub: 'उन ऐप में जिनका नीचे अपना नियम नहीं है।',
    rightOpen: 'ऐप खोलना',
    rightDangerous: 'भेजना, ख़रीदना, डिलीट करना',
    rightDangerousSub: 'सिर्फ़ आपके «हाँ» से, DuoWave की विंडो में: कभी आवाज़ से नहीं, कभी पिल में नहीं।',
    rightOnline: 'इंटरनेट पर मॉडल को स्क्रीन दिखाना',
    rightOnlineSub: 'जब सोच इस Mac के बाहर चलती है, तो स्क्रीनशॉट वहीं जाते हैं।',
    passwords: 'पासवर्ड और कार्ड की जानकारी',
    passwordsSub: 'यह सिर्फ़ आप टाइप करते हैं।',
    never: 'कभी नहीं',
    appsTitle: 'ऐप',
    appsNone: '«… में क्लिक और टाइप?» सवाल पर «हमेशा» जवाब देने के बाद यहाँ नियम आएगा। सवाल तब आता है जब «क्लिक और टाइप» «पूछें» हो।',
    appRemove: 'हटाएँ',
    neverApps: 'DuoWave, Keychain Access और Passwords: कभी नहीं, शीट में कुछ भी हो।',
    limitsTitle: 'लिमिट',
    steps: 'एक कमांड के स्टेप',
    minutes: 'एक कमांड के मिनट',

    // The key
    keyWindow: 'स्क्रीन कंट्रोल की कुंजी',
    keyRecord: 'रिकॉर्ड करें',
    keyPress: 'कॉम्बिनेशन दबाएँ',
    keyCancel: 'रद्द करें',
    keyNeedsModifier: 'इसमें ⌃, ⌥ या ⌘ वाला कॉम्बिनेशन चाहिए।',
    keyUnknown: 'यह कुंजी नहीं ली जा सकती।',
    keyDefault: (label: string) => `पहले जैसा: ${label}`,
    keyHint: 'बोलते समय दबाकर रखें। छोड़ा, और DuoWave शुरू करता है।',

    // The switch
    onTitle: 'इस Mac पर स्क्रीन कंट्रोल',
    onSub: 'DuoWave आपकी कमांड से स्क्रीन पर क्लिक और टाइप करता है। Dexter-1 मॉडल इसी Mac पर चलता है।',
    experimental: 'एक्सपेरिमेंटल फ़ीचर',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'कमांड के स्टेप',
    notesTitle: 'ऐप के लिए नोट',
    notesSub: 'संकेत जो DuoWave ऐप में काम करते समय पढ़ता है।',
    notesHint: 'हर लाइन एक नोट है, हर ऐप के लिए पाँच तक। नोट «स्क्रीन पर क्या चलेगा» के सवालों की जगह नहीं लेते।',
    notesNoApps: 'जब DuoWave ऐप में काम करे और आप «हमेशा» जवाब दें, तभी ऐप यहाँ आएँगे।',
    notesPlaceholder: 'जैसे: सिर्फ़ निजी चैट में जवाब दो',
    notesSave: 'सेव करें',
    notesCancel: 'रद्द करें',
    notesDelete: 'नोट डिलीट करें',
    notesWith: 'नोट के साथ',
    notesAdd: 'ऐप जोड़ें',
    notesPick: 'ऐप चुनें',
    // The layer over the screen: the question in place
};

export default hi;

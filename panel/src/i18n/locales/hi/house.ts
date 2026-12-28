// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/house.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/house';

const hi: PartialTranslation<typeof ru> = {
    blockTitle: (name) => `“${name}” को ब्लॉक करें?`,
    blockText: 'जब तक आप इसे फिर से अनुमति नहीं देंगे, यह जवाब देना बंद कर देगा।',
    blockOk: 'ब्लॉक करें',
    addressUnknown: 'पता पता नहीं',
    lastSeen: (address, ago) => `${address} · ${ago} देखा गया`,
    feedNoAnswer: (error) => `फ़ीड ने जवाब नहीं दिया: ${error}`,
    latestInstalled: 'सबसे नई वर्ज़न इंस्टॉल है।',
    installTitle: (version) => `वर्ज़न ${version} इंस्टॉल करें?`,
    installTextStation: 'DuoWave रीस्टार्ट होगा और स्पीकर अपने आप फिर से कनेक्ट हो जाएगा।',
    installTextDevice: 'DuoWave रीस्टार्ट होगा और पैनल अपने आप इंतज़ार करेगा।',
    installTextFromComputer: 'जो कंप्यूटर स्पीकर चलाता है, वही इसे इंस्टॉल करेगा: यह सेटिंग्स की कॉपी लेगा, नई वर्ज़न RAM से आज़माएगा और DuoWave को रीस्टार्ट करेगा। स्पीकर अपने आप फिर से कनेक्ट हो जाएगा।',
    fromComputerStarted: 'कंप्यूटर स्पीकर पर नई वर्ज़न इंस्टॉल कर रहा है — करीब एक मिनट।',
    installOk: 'इंस्टॉल करें',
    updates: 'अपडेट',
    version: (version) => `वर्ज़न ${version}`,
    urgent: 'ज़रूरी अपडेट',
    urgentText: 'यह इस वर्ज़न में कुछ ज़रूरी ठीक करता है।',
    urgentAuto: 'DuoWave इसे एक घंटे में अपने आप इंस्टॉल कर देगा; आप चाहें तो अभी कर सकते हैं।',
    urgentManual: 'इसे जल्द से जल्द इंस्टॉल करें।',
    availableVersion: 'वर्ज़न उपलब्ध है: ',
    noFeed: 'रिलीज़ फ़ीड सेट नहीं है: DuoWave अपडेट नहीं देखता।',
    checking: 'नई वर्ज़न के लिए जाँच जारी है…',
    noNewVersions: (ago: string) => `कोई नया वर्ज़न नहीं, ${ago} जाँचा गया`,
    notChecked: 'अभी जाँचा नहीं गया।',
    installing: 'इंस्टॉल हो रहा है। DuoWave रीस्टार्ट होगा और कुछ सेकंड में वापस आ जाएगा।',
    trialTrying: (version, until) =>
        `वर्ज़न ${version} स्पीकर की मेमोरी से ${until} तक आज़माया जा रहा है। अगर यह फेल हो गया, तो स्पीकर अपने आप पिछली वर्ज़न पर लौट जाएगा।`,
    trialWaiting: (version) =>
        `वर्ज़न ${version} ने परीक्षा पास कर ली और पिछली वर्ज़न की जगह ले ली है: जैसे ही स्पीकर शांत होगा, DuoWave कुछ सेकंड के लिए रीस्टार्ट होगा।`,
    trialStuck: (version, why) => `वर्ज़न ${version} मेमोरी से चल रही है, पर अभी डिस्क पर नहीं लिखी गई: ${why}`,
    trialAppsPaused: 'परीक्षा के लिए स्पीकर के ऐप बंद हैं और अपने आप फिर से चालू हो जाएँगे।',
    check: 'जाँचें',
    installingShort: 'इंस्टॉल हो रहा है…',
    updateWindowTitle: (version: string) => `${version} पर अपडेट हो रहा है`,
    updateWindowStarting: 'डाउनलोड शुरू हो रहा है…',
    updateWindowDownloaded: (done: string, total: string) => `${total} में से ${done} MB डाउनलोड हुआ`,
    updateWindowDownloadedSoFar: (done: string) => `${done} MB डाउनलोड हुआ`,
    updateWindowInstalling: 'नई वर्ज़न इंस्टॉल हो रही है…',
    updateWindowRestarting: 'DuoWave रीस्टार्ट हो रहा है। पैनल अपने आप वापस आ जाएगा।',
    updateWindowKeepOn: 'कंप्यूटर चालू और DuoWave खुला रखें। जब सब तैयार हो जाएगा, ऐप अपने आप रीस्टार्ट हो जाएगा।',
    updateWindowHide: 'छिपाएँ',
    updateWindowFailed: 'अपडेट इंस्टॉल नहीं हुआ',
    updateWindowRetry: 'फिर से कोशिश करें',
    updateWindowDone: (version: string) => `हो गया: वर्ज़न ${version} इंस्टॉल है`,
    update: 'अपडेट करें',
    updateBoth: (version) => `कंप्यूटर और स्पीकर, दोनों को ${version} पर अपडेट करें`,
    installTextComputerFirst:
        'कंप्यूटर स्पीकर को सिर्फ़ अपनी वर्ज़न देता है, और वह इससे पुरानी है। पहले इस कंप्यूटर पर DuoWave अपडेट होगा — यह रीस्टार्ट होगा और विंडो फिर से खुलेगी। फिर कंप्यूटर अपने आप स्पीकर पर नई वर्ज़न इंस्टॉल करेगा: यह सेटिंग्स की कॉपी लेगा, उसे RAM से आज़माएगा और DuoWave को रीस्टार्ट करेगा। और कुछ दबाने की ज़रूरत नहीं।',
    computerFirstStarted: (version) => `इस कंप्यूटर पर DuoWave अपडेट हो रहा है। जैसे ही यह ${version} चलाएगा, स्पीकर अपने आप आगे अपडेट हो जाएगा।`,
    followsComputer: (version) => `स्पीकर कंप्यूटर के बाद ${version} पर अपडेट होगा — अपने आप, जब कंप्यूटर नई वर्ज़न चलाएगा।`,
    stationAhead: (station, computer) =>
        `स्पीकर पर DuoWave ${station} है, जो इस कंप्यूटर (${computer}) से नया है। कंप्यूटर पर DuoWave अपडेट करें।`,
    computerFailed: (error) => `कंप्यूटर ने स्पीकर अपडेट नहीं किया: ${error}`,
    installTextOwn: 'इस कंप्यूटर पर DuoWave रीस्टार्ट होगा और विंडो फिर से खुलेगी।',
    urgentByComputer: 'जो कंप्यूटर स्पीकर चलाता है, वह ऑनलाइन होते ही इसे अपने आप इंस्टॉल कर देगा; आप चाहें तो अभी भी कर सकते हैं।',
    installAlone: 'कंप्यूटर के बिना इंस्टॉल करें',
    installAloneTitle: (version) => `${version} को कंप्यूटर के बिना इंस्टॉल करें?`,
    installAloneText:
        'आमतौर पर स्पीकर को उसी कंप्यूटर से अपडेट मिलता है जो उसे चलाता है: वह सेटिंग्स की कॉपी लेकर अपनी वर्ज़न इंस्टॉल करता है। उसके बिना स्पीकर अपने आप रिलीज़ से नई वर्ज़न डाउनलोड करेगा, उसका सिग्नेचर जाँचेगा और उसे RAM से आज़माएगा — अगर वह फेल हो गई, तो स्पीकर पिछली वर्ज़न पर लौट जाएगा। कंप्यूटर के वापस आने पर उस पर भी DuoWave अपडेट करें।',
};

export default hi;

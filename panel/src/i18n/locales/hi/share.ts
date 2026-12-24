// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const hi: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'ऐप के लिंक एडमिन ही की अनुमति देते हैं',
    cannotAsk: 'पैनल पूछ नहीं सकता',
    badSender: 'from: person या app/<id>',
    cannotShare: 'पैनल “शेयर” नहीं दिखा सकता',
    fileNotHouse: 'फ़ाइल घर के फ़ोल्डर में पता होना चाहिए: files/…',
    nothingToSend: 'भेजने के लिए कुछ नहीं: address या text चाहिए',
    cannotRecord: 'पैनल रिकॉर्ड नहीं कर सकता',
    folderNotHouse: 'फ़ोल्डर घर के फ़ोल्डर में पता होना चाहिए: files/…',
    recordCancelled: 'रिकॉर्डिंग रद्द हुई',
    recordBusy: 'रिकॉर्डिंग पहले से चल रही है',
    draftNoShare: 'ड्राफ़्ट नहीं भेजता',
    draftNoFolder: 'ड्राफ़्ट का अपना फ़ोल्डर नहीं होता',
    draftSettings: 'ड्राफ़्ट की सेटिंग्स वर्कशॉप में बदली जाती हैं',
    settingsAdminOnly: 'ऐप की सेटिंग्स एडमिन ही बदलता है',
    title: 'शेयर करें',
    textOnly: 'टेक्स्ट',
    fileNotReady: (why: string) => `फ़ाइल तैयार नहीं है: ${why}`,
    menuFailed: (why: string) => `मेन्यू नहीं खुला: ${why}`,
    savedToVideos: (name: string) => `“Videos” में सेव हुआ: ${name}`,
    downloaded: 'डाउनलोड हुआ',
    textCopied: 'टेक्स्ट कॉपी हुआ',
    copyRefused: 'ब्राउज़र ने कॉपी नहीं करने दिया। टेक्स्ट चुनकर खुद कॉपी करें।',
    pageOpened: (title: string, fromApp: boolean) =>
        `“${title}” पेज नए टैब में खुला: वहाँ फ़ाइल चुनें ${fromApp ? '“Videos” या डाउनलोड से' : 'अपने फ़ोल्डर से'}.`,
    sent: (title: string) => `भेजा गया: ${title}`,
    done: 'हो गया',
    sendMenu: 'भेजें…',
    saveToVideos: '“Videos” में सेव करें',
    download: 'डाउनलोड करें',
    copyText: 'टेक्स्ट कॉपी करें',
    sending: 'भेजा जा रहा है…',
    gatewaySendsTitle: 'DuoWave भेजेगा',
    pagesTitle: 'प्लेटफ़ॉर्म, फ़ाइल खुड़ अपलोड करें',
    send: 'भेजें',
    openPage: 'खोलें',
    recordTitle: 'अपनी आवाज़ में रिकॉर्ड करें',
    upTo: (seconds: number) => `${seconds} सेकंड तक`,
    saving: 'सेव हो रहा है…',
    record: 'रिकॉर्ड करें',
    stop: (seconds: number) => `रोकें · ${seconds} सेकंड`,
    cancel: 'रद्द करें',
    micToApp: 'माइक्रोफ़ोन पैनल खोलता है, ऐप की विंडो उसे कभी नहीं पाती। रिकॉर्डिंग ऐप के फ़ोल्डर में जाती है।',
    intoFolder: (name: string) => `रिकॉर्डिंग “${name}” में जाएगी।`,
    asks: (title: string) => `“${title}” माँग रहा है`,
    once: 'एक बार जवाब दें, फिर कोई सवाल नहीं। इसे ऐप के “Links” में बदल सकते हैं।',
    allowAll: 'सब अनुमति दें',
    notNow: 'अभी नहीं',
    leavesHouseShort: 'घर से बाहर जाता है',
};

export default hi;

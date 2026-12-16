// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const hi: PartialTranslation<typeof ru> = {
    reading: 'पढ़ रहा है…',
    // «How it learns»
    learnTitle: 'सीखता कैसे है',
    learn: 'रात में सीखें',
    learnAbout:
        'रात में स्लीप इवेंट लॉग में देखता है कि आपने कहाँ Sense या बातचीत की विंडो को ठीक किया, और उदाहरण व थ्रेशोल्ड मूव्स ढूँढता है — सीधे नियमों से, बिना मॉडल के. रात अभी शुरू की जा सकती है: मेमोरी → स्लीप।',
    learnOff: 'बंद: Sense कोड के हिसाब से फैसला करता है।',
    apply: 'अपने आप लगाएँ',
    applyAbout: 'रात में जो मिला वह तुरंत लग जाता है, और इसे यहीं हटाया जा सकता है। बंद — हर चीज़ “स्वीकारें” का इंतज़ार करती है।',
    onlySee: 'यह सिर्फ़ वही बदल सकता है जिसे सेटिंग्स बदलने का हक़ है।',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `फैसले का इंतज़ार · ${n}`,
    waitingAbout: 'स्वीकार होने तक Sense इसका इस्तेमाल नहीं करता।',
    accept: 'स्वीकारें',
    reject: 'ठुकराएँ',
    acceptAll: 'सब स्वीकारें',
    rejectAll: 'सब ठुकराएँ',
    // «In use»
    inUseTitle: 'इस्तेमाल में',
    noneInUse: 'अभी कुछ नहीं: Sense कोड के हिसाब से फैसला करता है।',
    remove: 'हटाएँ',
    reset: 'वैसे ही वापस करें जैसे थे',
    resetTitle: 'वैसे ही वापस करें जैसे थे?',
    resetText:
        'इस्तेमाल में मौजूद सारे उदाहरण और थ्रेशोल्ड मूव्स हट जाएँगे, और Sense फिर कोड के हिसाब से फैसला करेगा। फैसले का इंतज़ार करने वाली चीज़ें रहेंगी।',
    resetOk: 'वापस करें',
    // An example
    forSense: 'Sense',
    forWindow: 'बातचीत की विंडो',
    rights: {
        self: 'खुद जवाब देना',
        new: 'एजेंट के लिए नया काम',
        work: 'जिस काम की बात है उसी पर',
        take: 'घर से कहा: इसे लो',
    },
    whys: {
        undone: 'काम तुरंत रोक दिया गया',
        moved: 'शब्द दूसरे काम में भेज दिए गए',
        gave_away: 'फेस ने खुद काम दे दिया',
        asked_agent: 'एजेंट से माँंगा गया',
        again: 'वेक वर्ड के साथ फिर कहा गया',
    },
    // Thresholds
    thresholdsTitle: 'थ्रेशोल्ड',
    thresholdsAbout:
        'रात थ्रेशोल्ड ज़्यादा से ज़्यादा 0.05 खिसकाती है, और वह भी पिछली खिसकाव के बाद 20 फैसलों के बाद: इससे ऊपर की गलत चुनाव इसे बढ़ाती हैं, ठीक किए गए “खुद” जवाब थोड़े नीचे इसे घटाते हैं।',
    keys: {
        agent: 'एजेंट को दें',
        small: (lang: string) => `छोटा मॉडल · ${lang}`,
        seat: (lang: string) => `Sense सीट · ${lang}`,
    },
    keyAbout: {
        agent: 'Sense को कितना यक़ीन हो तो वह खुद काम एजेंट को दे।',
        small: 'छोटे मॉडल को कितना यक़ीन हो तो उसका जवाब माना जाए।',
        seat: 'Sense सीट के मॉडल को कितना यक़ीन हो तो उसका जवाब माना जाए।',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · कोड में ${code}` : `${now}, कोड के हिसाब से`),
    bounds: (min: string, max: string) => `${min} से ${max} तक`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `थ्रेशोल्ड से ऊपर गलत: ${wrong}, नीचे ठीक किए: ${missed}, फैसले: ${decisions}`,
    removeMove: (then: string) => `हटाएँ — वापस ${then}`,
    // «Last 7 days»
    weekTitle: 'पिछले 7 दिन',
    weekAbout: 'इवेंट लॉग से।',
    picks: 'शब्द कहाँ गए',
    by: {
        sense: 'Sense',
        face: 'फेस',
        reader: 'फ्रेज़ पढ़ना',
        rules: 'नियम',
    },
    decisions: 'Sense के फैसले',
    corrections: 'सुधार',
    moved: 'शब्द भेजे गए',
    receipts: 'बिना सबूत “हो गया” कहा',
    offers: 'एजेंट को देने का प्रस्ताव',
    offersLine: (yes: number, no: number, late: number) => `हाँ ${yes} · नहीं ${no} · देर से ${late}`,
    window: 'बातचीत की विंडो',
    windowLine: (taken: number, dropped: number, missed: number) => `लिया ${taken} · नहीं लिया ${dropped} · ग़लत ${missed}`,
};

export default hi;

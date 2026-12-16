// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'बातचीत', other: 'बातचीत' })}`;

const hi: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `मैनुअल स्लीप · ${day}, ${time}`,
    nightAt: (day: string) => `${day} की रात`,
    running: 'चल रहा है…',
    rolledBack: 'रोलबैक हो गया। जो कुछ किया गया था, वह वापस आ गया।',
    didNothing: 'कुछ नहीं किया।',
    stateDone: 'हो गया',
    stateNothing: 'कोई काम नहीं',
    stateWaiting: 'इंतज़ार में',
    stateFailed: 'फेल',
    orderMerge: (said: string) => `डुप्लिकेट मिला दिया: ${said}`,
    orderClose: (said: string) => `अब ऐसा नहीं: ${said}`,
    orderPast: (said: string) => `हिस्ट्री में चला गया: ${said}`,
    orderDate: (said: string) => `“कल” की जगह तारीख: ${said}`,
    orderAlias: (summary: string) => `दूसरा नाम: ${summary}`,
    orderImportance: (said: string) => `इम्पॉर्टेंस फिर गिनी गई: ${said}`,
    orderRewrite: (said: string) => `फिर से लिखा गया: ${said}`,
    quote: (text: string) => `“${text}”`,
    diary: (name: string, day: string) => `डायरी: ${name} · ${day}`,
    homeSummary: (day: string) => `घर के लिए दिन का सारांश · ${day}`,

    offTitle: 'रिफ्लेक्शन बंद है',
    offAbout:
        'इसे चालू करें, और रात में मेमोरी दिन की बातचीत सोचती है: डुप्लिकेट मिलाती है, पुराना बंद करती है और दिन का सारांश लिखती है। सुबह यहाँ रिपोर्ट मिलती है, और कोई भी बदलाव वापस किया जा सकता है।',
    turnOn: 'चालू करें',
    nights: 'रातें',
    sleeping: 'स्लीप चल रहा है…',
    runNow: 'स्लीप अभी चलाएँ',
    sleepAt: (time: string, owner: string) => `${owner} के क्लॉक से ${time} पर स्लीप शुरू होता है, अगर चालू हिस्से के पास काम है।`,
    sleepingNow: 'स्लीप अभी चल रहा है।',
    pendingList: (n: number) => `रिफ्लेक्शन का इंतज़ार: ${conversations(n)}।`,
    pickModel: 'मेमोरी मॉडल चुनें',
    reading: 'पढ़ रहे हैं…',
    noNights: 'अभी कोई रात नहीं हुई। बातचीत के बिना रात बिना काम के गुज़रती है।',
    unfinished: 'अधूरा',

    nightTitle: 'रात',
    rollbackTitle: 'रात रोलबैक करें?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'इस रात जो कुछ किया गया, वह वापस पहले जैसा हो जाएगा, और जो पढ़ा गया, अगली रात फिर पढ़ा जाएगा।'
            : parts.length === 1
              ? `इस रात स्लीप के हिस्से “${parts[0]}” ने जो कुछ किया, वह वापस पहले जैसा हो जाएगा, और जो उसने पढ़ा, अगली रात फिर पढ़ा जाएगा।`
              : `इस रात स्लीप के हिस्सों ${formatList(parts.map((part) => `“${part}”`))} ने जो कुछ किया, वह वापस पहले जैसा हो जाएगा, और जो उन्होंने पढ़ा, अगली रात फिर पढ़ा जाएगा।`,
    rollbackOk: 'रोलबैक करें',
    undone: 'वापस लिया गया',
    undo: 'वापस लें',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `${from} से`,
    headManual: (day: string) => `मैनुअल स्लीप, ${day}`,
    headNight: (day: string) => `${day} की रात`,
    runningSpan: (span: string) => `चल रहा है ${span}`,
    attempts: (n: number) => `कोशिशें: ${n}`,
    thought: (n: number) => `सोची गईं: ${conversations(n)}`,
    rollBackNight: 'रात रोलबैक करें',
    rolledBackAt: (time: string) =>
        `रात ${time} पर रोलबैक हो गई। जो कुछ किया गया था, वह वापस आ गया, और जो पढ़ा गया, अगली रात फिर पढ़ा जाएगा।`,
    parts: 'स्लीप के हिस्से',
    partsRunning: 'स्लीप के हिस्से अभी भी काम कर रहे हैं…',
    partsSilent: 'स्लीप के हिस्सों ने कुछ नहीं कहा।',
    orderGroup: (n: number) => `ऑर्डर · ${n}`,
    lessonsGroup: (n: number) => `काम के सबक · ${n}`,
    lessonsAbout: 'सबक फ़ोल्डर के काम में तभी इस्तेमाल होता है, जब उसे स्वीकार किया गया हो। अस्वीकार किया गया फिर कभी प्रपोज़ नहीं होता।',
    lessonAccept: 'स्वीकार करें',
    lessonReject: 'अस्वीकार करें',
    lessonWaits: 'फ़ैसले का इंतज़ार',
    lessonAccepted: 'स्वीकार किया गया',
    lessonRejected: 'अस्वीकार किया गया',
    lessonClosed: 'अब ऐसा नहीं',
    lessonNoFolder: 'फ़ोल्डर अब नहीं है',
    notesGroup: (n: number) => `दिन के सारांश · ${n}`,
    summaryOrDiary: 'सारांश या डायरी',
    nextStep: 'नतीजे, किरदारों के सबक और कल के प्लान रिफ्लेक्शन के अगले स्टेप में आएँगे।',

    cloudTitle: 'क्लाउड में सोचें?',
    cloudText: (title: string) => `जिन बातचीत पर मेमोरी सोचती है, वे ${title} में जाएँगी। घर का मॉडल इसके बिना काम चलाता है।`,
    cloudOk: 'अनुमति दें',
    brainName: 'जवाबों का मॉडल',
    nowThinking: (title: string, model: string, where: string) => `अभी सोच रहा है ${title}, ${model}, ${where}`,
    whereCloud: 'क्लाउड में। जो सोचा जाता है, वह वहीं जाता है।',
    whereHome: 'घर में। बाहर कुछ नहीं जाता।',
    noHomeModel: 'घर में कोई मॉडल नहीं है, इसलिए मेमोरी इंतज़ार में है। लिस्ट में से क्लाउड वाला चुनें या घर में एक जोड़ें।',
    noBrainModel: '“मॉडल” पेज पर कोई मॉडल चुना नहीं गया, इसलिए मेमोरी इंतज़ार में है।',
    modelGone: 'यह मॉडल अब “मॉडल” पेज पर नहीं है, इसलिए मेमोरी इंतज़ार में है। दूसरा चुनें।',
    modelTitle: 'मेमोरी मॉडल',
    modelAbout:
        'यह मेमोरी के लिए सोचता है: रात में रिफ्लेक्शन, फिर बातचीत का जायज़ा। इसे जवाबों के मॉडल से अलग चुना जाता है, घर में या क्लाउड में।',
    addHomeModel: 'घर का मॉडल “मॉडल” पेज पर जोड़ा जाता है: इसी कंप्यूटर पर Ollama या LM Studio।',
    optionHome: 'अपना, घर में',
    optionHomeIs: (title: string, model: string) => `अपना, घर में: ${title}, ${model}`,
    optionBrain: 'जवाबों जैसा ही',
    optionBrainIs: (title: string, model: string) => `जवाबों जैसा ही: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'घर में',
    groupCloud: 'क्लाउड में',
    notInBrain: (model: string) => `${model}: “मॉडल” पेज पर नहीं है`,

    settingsTitle: 'स्लीप और रिफ्लेक्शन',
    waitingHere: 'यह मेमोरी मॉडल का इंतज़ार में है। इसे ऊपर, “कैसे याद रखता है” में चुना जाता है।',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `मेमोरी मॉडल ${title}, ${model}, ${cloud ? 'क्लाउड में' : 'घर में'} सोच रहा है।`,
    sleepLabel: 'स्लीप',
    sleepAbout: (owner: string, zone: string | null) =>
        `रात में, ${owner} के क्लॉक से शांत समय पर${zone ? ` (${zone})` : ''}, अगर चालू हिस्से के पास काम है।`,
    sleepTimeLabel: 'स्लीप का समय',
    runNowTitle: 'अभी स्लीप',
    runNowAbout: 'रात का इंतज़ार किए बिना स्लीप चलाएँ।',
    runShort: 'चलाएँ',
    reflection: 'रिफ्लेक्शन',
    reflectionDefault: 'डिफ़ॉल्ट में बंद।',
    reflectionAbout:
        'रात में दिन की बातचीत सोचता है। सुबह रिपोर्ट “रात का हिसाब” में मिलती है, कोई भी बदलाव वापस लिया जा सकता है, और पूरी रात रोलबैक की जा सकती है।',
    partOrder: 'ऑर्डर',
    partOrderAbout:
        'डुप्लिकेट मिलाता है, पुराना बंद करता है, दूसरे नाम जोड़ता है, “कल” को तारीख बनाता है, बीता हुआ हिस्ट्री में भेजता है और इम्पॉर्टेंस फिर गिनता है।',
    partDay: 'दिन का सारांश',
    partDayAbout: 'घर के लिए छोटा सारांश और बोलने वाले किरदार की डायरी में उसकी आवाज़ में एंट्री लिखता है।',
    workLessons: 'काम के सबक',
    workLessonsDefault: 'डिफ़ॉल्ट में बंद।',
    workLessonsAbout:
        'रात में पढ़ता है कि दिन में काम के फ़ोल्डर में क्या हुआ, और सबक प्रपोज़ करता है: यहाँ टेस्ट कैसे चलते हैं, जाल कहाँ है, इंसान ने क्या ठीक किया। सुबह उन्हें “रात का हिसाब” में स्वीकार या अस्वीकार किया जाता है।',
    senseLessons: 'Sense सीखता है',
    senseLessonsDefault: 'डिफ़ॉल्ट में बंद।',
    senseLessonsAbout:
        'रात में इवेंट लॉग में देखता है कि आपने कहाँ Sense और बातचीत की विंडो ठीक की, और उदाहरण व थ्रेशोल्ड बदलाव प्रपोज़ करता है। उन्हें सेटिंग्स → Sense में स्वीकार किया जाता है।',
    senseGroup: (n: number) => `Sense सीखता है · ${n}`,
    senseAbout: 'जो मिला, वह तभी इस्तेमाल होता है जब सेटिंग्स → Sense में स्वीकार किया गया हो (या वहाँ “अपने आप लागू करें” चालू हो)।',
    senseStates: {
        proposed: 'फ़ैसले का इंतज़ार',
        applied: 'इस्तेमाल में',
        rejected: 'अस्वीकार किया गया',
        removed: 'हटाया गया',
        reset: 'वापस पहले जैसा',
        rolled_back: 'रोलबैक हुआ',
        gone: 'अब सेव नहीं है',
    },
    senseWindow: 'विंडो',
    nextStepShort: 'नतीजे, किरदारों के सबक और कल के प्लान अगले स्टेप में आएँगे।',
};

export default hi;

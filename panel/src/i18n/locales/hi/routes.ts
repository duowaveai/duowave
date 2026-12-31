// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/routes.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/routes';

const hi: PartialTranslation<typeof ru> = {
    whoAnswers: 'कौन जवाब देता है',
    pillOwn: 'अपना',
    pillOwnYandex: 'अपना + स्पीकर',
    pillYandex: 'स्पीकर',
    pillYandexOwn: 'स्पीकर + अपना',
    pillOff: 'बंद',
    noteOwn: 'सिर्फ़ हमारा कोड जवाब देता है',
    noteOwnYandex: 'पहले हमारा, जो नहीं जानता वह स्पीकर संभाल लेता है',
    noteYandex: 'पूरा स्पीकर को सौंप दिया जाता है',
    noteOff: 'कोई नहीं: request “अभी सपोर्ट नहीं” में जाएगा',
    musicOwn: 'सिर्फ़ आपका “म्यूज़िक” फ़ोल्डर और म्यूज़िक वाले ऐप',
    musicOwnYandex: 'पहले आपका “म्यूज़िक” फ़ोल्डर, जो उसमें नहीं है वह स्पीकर चलाता है',
    musicFolder: '“म्यूज़िक” फ़ोल्डर',
    musicEmpty: 'अभी खाली है। अपने गाने यहाँ रखिए',
    musicAlso: {
        mac: (name: string) => `“${name}” Mac का “म्यूज़िक” फ़ोल्डर भी बजता है`,
        computer: (name: string) => `“${name}” कंप्यूटर का “म्यूज़िक” फ़ोल्डर भी बजता है`,
    },
    waitingGateway: 'हब का इंतज़ार है…',
    search: 'खोजें',
    searchLabel: 'क्षमताओं में खोजें',
    changeSuffix: ', बदलें',
    served: (mine: number, yandex: number) => `हमारे ${mine}, स्पीकर के ${yandex}`,
    noRequests: 'अभी कोई request नहीं',
    noOwnImplementation: 'अपना implementation नहीं है',
    nothingFound: 'कुछ नहीं मिला।',
    relayNote: 'अभी mode “स्पीकर” है: यह “स्पीकर + आपका AI” और “आपका AI” में असर करेगा। ',
    ownNote: 'अभी mode “आपका AI” है: “स्पीकर” के steps छोड़ दिए जाते हैं, और “स्पीकर + आपका AI” में वे जैसे हैं वैसे ही चलते हैं। ',
    mayEditNote: 'कौन जवाब देगा, वह चुनने के लिए row पर टैप करें। चुनाव तुरंत लागू होता है, बिना restart के। ',
    adminOnlyNote: 'कौन जवाब देगा, यह सिर्फ़ मालिक चुन सकता है। ',
    envDefault: 'नई database के लिए .env का ROUTES ही default रहता है।',
    envChanged: ' अभी पैनल से किए गए बदलाव लागू हैं। ',
    envIsDefault: ' अभी default लागू है। ',
    count: (n: number) => `${n} ${plural(n, { one: 'क्षमता', other: 'क्षमताएँ' })}।`,
    sheetLabel: (title: string) => `कौन जवाब देगा: ${title}`,
    close: 'बंद करें',
    withoutYandexInOwn: '“आपका AI” में स्पीकर जवाब नहीं देता।',
    willBecome: (to: string, from: string) => `“${from}” की जगह “${to}” हो जाएगा`,
    applying: 'लागू हो रहा है…',
    apply: 'लागू करें',
    cancel: 'रद्द करें',
    adminOnly: 'कौन जवाब देगा, यह सिर्फ़ मालिक चुन सकता है।',
};

export default hi;

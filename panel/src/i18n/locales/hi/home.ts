// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/home.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/home';

const hi: PartialTranslation<typeof ru> = {
    modeRelay: 'स्पीकर',
    modeGateway: 'स्पीकर + आपका AI',
    modeOwn: 'आपका AI',
    modeUnavailable: 'यह मोड अभी यहाँ चालू नहीं किया जा सकता।',
    modeGroup: 'कौन जवाब देता है',
    switching: 'बदला जा रहा है — स्पीकर कुछ सेकंड में दोबारा कनेक्ट हो जाएगा…',
    reconnecting: 'स्पीकर नए मोड में दोबारा कनेक्ट हो रहा है…',
    collapse: 'छोटा करें',
    more: 'और देखें',
    adminSwitches: ' इसे एडमिन बदलता है।',
    yandexEar: 'स्पीकर का क्लाउड सुनना',
    yandexEarNote: 'अपनी सुनने की सुविधा न होने पर सवाल स्पीकर का क्लाउड पहचानता है और जवाब आपका AI देता है। इसके लिए आवाज़ स्पीकर के क्लाउड पर जाती है।',
    autoNow: (mode, reason, since, from) => `अभी “${mode}”: ${since} से ${reason}। जब “${from}” फिर उपलब्ध होगा तो मैं उस पर लौट आऊँगा।`,
    stayIn: (mode) => `“${mode}” में रहें`,
    warnTitle: 'स्पीकर की आवाज़ चुनी गई है — स्पीकर के क्लाउड के बिना यह नहीं बजेगी',
    warnText: '“आपका AI” मोड में इसकी जगह हमारी आवाज़ बोलेगी (या अगर अपना आवाज़ सर्वर न हो तो स्पीकर चुप रहेगा)। अपनी आवाज़ चुनें — या ऐसे ही आगे बढ़ें।',
    pickOwnVoice: 'अपनी आवाज़ चुनें',
    proceed: 'जारी रखें',
    cancel: 'रद्द करें',
    whoAnswered: 'किसने कितने जवाब दिए',
    relayObserves: '“स्पीकर” मोड: जवाब स्पीकर देता है, DuoWave सिर्फ देखता है।',
    warmingUp: 'DuoWave तैयार हो रहा है — यह एक सेकंड में दिख जाएगा।',
    legendOwn: 'अपना',
    legendYandex: 'स्पीकर',
    legendOff: 'बंद',
    capabilities: (n) => `${n} ${plural(n, { one: 'क्षमता', other: 'क्षमताएँ' })}`,
    sayToStation: 'स्पीकर से कुछ कहें — यहाँ दिखेगा कि किसने जवाब दिया।',
    servedSince: (own, yandex) => `शुरुआत से अब तक: हमने — ${own} · स्पीकर ने — ${yandex}`,
    couldNot: (n) => ` · नहीं कर पाए — ${n}`,
    recentRequests: 'हाल के अनुरोध',
    conversationHistory: 'बातचीत का इतिहास',
    notYet: 'अभी उपलब्ध नहीं',
    allCount: (n) => `सभी ${n}`,
    quoted: (text) => `“${text}”`,
};

export default hi;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const hi: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `“${name}”`),
    title: (name: string) => `${name} इंस्टॉल करें`,
    lead: 'जो भी ज़रूरी है, मैं सब इंस्टॉल कर दूँगा और बता दूँगा कब से इसे बुला सकते हैं।',
    what: 'क्या इंस्टॉल होगा',
    rights: 'एक साथ अनुमति दें',
    cancel: 'अभी नहीं',
    start: 'सब इंस्टॉल करें',
    close: 'बंद करें',
    hide: 'छिपाएँ',
    retry: 'फिर से कोशिश करें',
    open: 'खोलें',
    later: 'ऐप के कार्ड से आगे बढ़ें — विज़ार्ड दिखाएगा कहाँ रुका था।',
    resume: 'इंस्टॉल जारी रखें',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} घर में जवाब देगा`,
    stepVoice: 'कंप्यूटर पर आवाज़',
    stepApp: (name: string) => `${name} शुरू हो रहा है`,


    sayWord: (word: string) => `कहें: “${word}, कैसे हो?”`,
    sayPhrase: (word: string, phrase: string) => `कहें: “${word}, ${phrase}”`,
    vpnPhrase: 'VPN चालू करो',
    readyApp: (name: string) => `हो गया: ${name} चल रहा है`,
    settling: (name: string) => `${name} अभी सेट हो रहा है`,
    settlingModel: (name: string, percent: number) => `${name} सेट हो रहा है · मॉडल ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} सेट हो रहा है · आवाज़ ${percent} %`,
    settlingStalled: (name: string) => `${name} सेट हो रहा है · डाउनलोड रुक गया — फिर से कोशिश कर रहा हूँ`,
    settlingAway: (name: string) => `${name} सेट हो रहा है · कंप्यूटर का इंतज़ार`,
    settlingFailed: (name: string) => `${name}: आवाज़ इंस्टॉल नहीं हुई`,
    settlingTitle: (name: string) => `${name} सेट हो रहा है`,
    settlingAbout: 'किरदार और उसका वेक वर्ड तैयार हैं। आवाज़ कंप्यूटर पर इंस्टॉल हो रही है — तब तक पुरानी आवाज़ जवाब देती है, नई अपने आप चालू हो जाएगी।',
    settlingModelRow: 'आवाज़ का मॉडल',
    settlingModelWait: 'डाउनलोड तैयार कर रहा हूँ',
    settlingModelDone: 'इंस्टॉल हो गया',
    settlingAwayLong: 'कंप्यूटर ऑफ़लाइन है — वापस आते ही आगे बढ़ेगा',
    settlingVoiceRow: 'किरदार की आवाज़',
    settlingVoiceOn: 'चालू हो रही है',
    settlingVoiceLater: 'मॉडल के बाद',
    settlingDrop: 'देखना बंद करें',
    settlingNothingToRetry: 'फिर से करने को कुछ नहीं: आवाज़ अब मॉडल का इंतज़ार नहीं कर रही।',
    pillWaits: (name: string) => `${name} — स्पीकर का इंतज़ार`,
    pillPreparing: (name: string) => `${name} — स्पीकर पर तैयारी चल रही है`,
    pillBlocked: (name: string) => `${name}: स्पीकर अपना सेट डाउनलोड नहीं कर पा रहा`,
    blockedTitle: (name: string) => `${name} अभी इंस्टॉल नहीं हो रहा`,
    blockedText: (why: string) => `स्पीकर इस किरदार वाला सेट डाउनलोड नहीं कर पा रहा। मैं हर दो मिनट में फिर कोशिश करता हूँ। वजह: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'फ़ीड जवाब नहीं दे रही',
    blockedDrop: 'इंस्टॉल न करें',
    blockedKeep: 'रुकें',
    pillGoing: (name: string, percent: number) => `${name} इंस्टॉल हो रहा है, ${percent}%`,
    pillMany: (count: number, percent: number) => `${count} ${plural(count, { one: 'ऐप इंस्टॉल हो रहा है', other: 'ऐप इंस्टॉल हो रहे हैं' })}, ${percent}%`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `हो गया: ${name}`,
    engineSection: 'आवाज़ का मॉडल',
    engineOnReady: (engine: string) => `${engine} पर आवाज़ — पहले से इंस्टॉल है`,
    engineOther: 'दूसरा चुनें',
    engineReady: 'कंप्यूटर पर पहले से इंस्टॉल है',
    engineLoading: (percent: number) => `डाउनलोड हो रहा है · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `${gb} GB डाउनलोड होगा · RAM करीब ${ram} GB`,
    engineWay: { snapshot: 'इसके लिए आवाज़ पहले से तैयार है', reference: 'आवाज़ सैंपल से बनाएगा', none: '' },
    engineNoRoom: (need: string, free: string) => `जगह नहीं है: ${need} GB चाहिए, ${free} GB खाली है`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `कंप्यूटर पर ${free} GB खाली है: ${names.join(' और ')} में नहीं समाएगा। ${fit} ${size ? `समा जाएगा — ${size} GB` : 'पहले से इंस्टॉल है'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `कंप्यूटर पर ${free} GB खाली है। सबसे छोटे मॉडल, ${smallest}, को ${need} GB चाहिए। ${more} GB और खाली करें।`,
    ramShort: (need: string, free: string) => `RAM कम है: आवाज़ को करीब ${need} GB चाहिए, ${free} GB खाली है — थोड़ा अटक सकता है।`,
    turboAway: (computer: string) => `कंप्यूटर “${computer}” ऑफ़लाइन है — आवाज़ तब इंस्टॉल होगी जब वह जागे। आपकी पसंद सेव रहेगी।`,
    stepModel: (engine: string, computer: string) => `${engine} मॉडल “${computer}” पर`,
    stepVoiceOn: (name: string, computer: string) => `“${name}” की आवाज़ “${computer}” पर`,
    doneTitle: 'हो गया',
    alice: 'स्पीकर',
};

export default hi;

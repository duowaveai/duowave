// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const hi: PartialTranslation<typeof ru> = {
    keepNone: 'न रखें',
    keepWeek: 'एक हफ़्ता',
    keepMonth: 'एक महीना',
    keepYear: 'एक साल',
    keepDays: (days: number) => `${days} दिन`,
    noSessions: 'हब ने सेशन नहीं दिए। बाद में फिर से कोशिश करें।',

    stationTitle: 'स्पीकर',
    disconnected: (ago: string) => `${ago} पहले डिस्कनेक्ट हुआ`,
    connected: (ago: string) => `${ago} पहले कनेक्ट हुआ`,
    firmware: 'फ़र्मवेयर',
    events: 'इवेंट',
    canSpeak: 'बोल सकता है',
    yandexOn: 'स्पीकर का क्लाउड कनेक्ट है',
    yandexOff: 'स्पीकर का क्लाउड नहीं है',

    noWords: 'कोई शब्द नहीं',
    quote: (text: string) => `“${text}”`,
    quotePartial: (text: string) => `“${text}…”`,
    playAt: (time: string) => ` ${time} पर`,
    noSteps: 'कोई स्टेप नहीं: रिक्वेस्ट शुरू होने से पहले ही ख़त्म हो गई।',

    keepLabel: 'जर्नल रखें',
    keepAria: 'रिक्वेस्ट जर्नल कितने दिन रखें',
    deleteAllNow: 'पूरा रिक्वेस्ट जर्नल अभी डिलीट हो जाएगा।',
    deleteOlderNow: (days: number) => `${days} दिन से पुरानी रिक्वेस्ट अभी डिलीट हो जाएँगी।`,
    delete: 'डिलीट करें',

    requests: 'रिक्वेस्ट',
    notKept: 'नहीं रखी जातीं',
    keptFor: (days: number) => `${days} दिन रखी जाती हैं`,
    emptyStation: 'अभी कुछ नहीं। स्पीकर से पूछें, और जवाब देते समय रिक्वेस्ट यहाँ दिखेगी।',
    emptyComputer: 'अभी कुछ नहीं। “बोलें” दबाकर पूछें, और जवाब देते समय रिक्वेस्ट यहाँ दिखेगी।',
    loading: 'लोड हो रहा है…',
    more: 'और',

    noRightStation: 'स्पीकर से जो कहा गया, वह सिर्फ़ वही देख सकता है जिसे एडमिन ने जर्नल का हक़ दिया है।',
    noRightComputer: 'DuoWave से जो कहा गया, वह सिर्फ़ वही देख सकता है जिसे एडमिन ने जर्नल का हक़ दिया है।',
    unsupported: 'अभी सपोर्ट नहीं',
    unsupportedEmpty: 'खाली: जो भी माँगा गया, वह सब किसी ने निपटा दिया।',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `“${name ?? '…'}” शब्द से` : activator === 'button' ? 'बटन से' : activator === 'answer' ? 'सवाल का जवाब' : 'टाइप किया',
    firstWord: (time: string) => `पहला शब्द ${time} में`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `टोकन ${input} → ${output}${cached ? `, ${cached} कैश से` : ''}${rounds > 1 ? `, ${rounds} राउंड` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'सोच',
    thinkingCard: (tokens: string, n: number) => `कार्ड ${tokens} ${plural(n, { one: 'टोकन', other: 'टोकन' })}`,
    thinkingFast: (step: string) => `फ़ास्ट रास्ता: ${step}`,
    thinkingOpened: (groups: string) => `खुला: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'राउंड', other: 'राउंड' })}`,
    thinkingFirstWord: (time: string) => `पहला शब्द ${time}`,
    thinkingShadow: {
        hit: 'शैडो में कार्ड: यही काफ़ी होता',
        miss: 'शैडो में कार्ड: यही काफ़ी न होता',
        none: 'शैडो में कार्ड: किसी टूल की ज़रूरत नहीं',
    },
    thinkingWaits: (n: number) => `इंतज़ार: ${n}`,
    thinkingNext: {
        cut: 'बीच में रोका',
        repeated: 'दोहराया',
        not_that: 'वह नहीं',
        answered: 'सवाल का जवाब दिया',
    },
    thinkingGroups: {
        weather: 'मौसम',
        news: 'ख़बरें',
        calendar: 'कैलेंडर',
        timers: 'टाइमर',
        alarms: 'अलार्म',
        memory: 'मेमोरी',
        works: 'काम',
        music: 'संगीत',
        radio: 'रेडियो',
        sound: 'आवाज़',
    },
};

export default hi;

// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const tl: PartialTranslation<typeof ru> = {
    reading: 'Binabasa…',
    // «How it learns»
    learnTitle: 'Paano natututo',
    learn: 'Matuto sa gabi',
    learnAbout:
        'Sa gabi, tinitingnan ng tulog ang event log kung saan mo binawi ang Sense o ang conversation window, at hanap ang mga halimbawa at pagbabago ng threshold — sa simpleng rules, walang Model. Maaaring simulan ang gabi ngayon sa Memory → Sleep.',
    learnOff: 'Off: nagde-decide ang Sense ayon sa code.',
    apply: 'I-apply nang mag-isa',
    applyAbout: 'Ang natagpuan sa gabi ay agad nagagamit, at maaari itong alisin dito. Off — hinihintay ng bawat isa ang "Accept".',
    onlySee: 'Ang makakapagbago lang nito ay may karapatang baguhin ang Mga Setting.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Hinihintay ang desisyon · ${n}`,
    waitingAbout: 'Hanggang hindi ito tatanggapin, hindi ito ginagamit ng Sense.',
    accept: 'Accept',
    reject: 'Reject',
    acceptAll: 'Accept lahat',
    rejectAll: 'Reject lahat',
    // «In use»
    inUseTitle: 'Ginagamit',
    noneInUse: 'Wala pa: nagde-decide ang Sense ayon sa code.',
    remove: 'Alisin',
    reset: 'Ibalik sa dati',
    resetTitle: 'Ibalik sa dati?',
    resetText:
        'Mawawala ang lahat ng halimbawa at pagbabago ng threshold na ginagamit ngayon, at magde-decide ulit ang Sense ayon sa code. Ang hinihintay ang desisyon ay mananatili.',
    resetOk: 'Ibalik',
    // An example
    forSense: 'Sense',
    forWindow: 'Conversation window',
    rights: {
        self: 'sumagot nang mag-isa',
        new: 'bagong task para sa Agent',
        work: 'sa Trabaho na tinutukoy',
        take: 'sinabi sa Home: kunin',
    },
    whys: {
        undone: 'agad na pinatay ang task',
        moved: 'inilipat ang mga salita sa ibang Trabaho',
        gave_away: 'ibinigay mismo ng face ang task',
        asked_agent: 'hiningi ang Agent',
        again: 'inulit gamit ang Wake word',
    },
    // Thresholds
    thresholdsTitle: 'Mga Threshold',
    thresholdsAbout:
        'Binabago ng gabi ang threshold nang hindi hihigit sa 0.05, at pagkatapos lang ng 20 desisyon mula noong huling pagbabago: ang mga maling pick sa itaas nito ay pinaaakyat ito, ang binawing mga sagot na "mag-isa" na bahagyang mas mababa ay pababain ito.',
    keys: {
        agent: 'Ibigay sa Agent',
        small: (lang: string) => `Maliit na Model · ${lang}`,
        seat: (lang: string) => `Puwesto ng Sense · ${lang}`,
    },
    keyAbout: {
        agent: 'Gaano ka-sigurado dapat ang Sense para ibigay nang mag-isa ang task sa Agent.',
        small: 'Gaano ka-sigurado dapat ang maliit na Model para tumayo ang sagot nito.',
        seat: 'Gaano ka-sigurado dapat ang Model ng puwesto ng Sense para tumayo ang sagot nito.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · sa code ${code}` : `${now}, tulad sa code`),
    bounds: (min: string, max: string) => `mula ${min} hanggang ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `mali sa itaas ng threshold: ${wrong}, binawi sa ibaba: ${missed}, desisyon: ${decisions}`,
    removeMove: (then: string) => `Alisin — babalik sa ${then}`,
    // «Last 7 days»
    weekTitle: 'Nakaraang 7 araw',
    weekAbout: 'Mula sa event log.',
    picks: 'Saan napunta ang mga salita',
    by: {
        sense: 'Sense',
        face: 'Ang face',
        reader: 'Pagbasa ng phrase',
        rules: 'Mga Rule',
    },
    decisions: 'Mga desisyon ng Sense',
    corrections: 'Mga pagwawasto',
    moved: 'Mga salitang inilipat',
    receipts: 'Nagsabing "tapos" nang walang patunay',
    offers: 'Nag-alok na ibigay sa Agent',
    offersLine: (yes: number, no: number, late: number) => `oo ${yes} · hindi ${no} · huli ${late}`,
    window: 'Conversation window',
    windowLine: (taken: number, dropped: number, missed: number) => `kinuha ${taken} · hindi kinuha ${dropped} · mali ${missed}`,
};

export default tl;

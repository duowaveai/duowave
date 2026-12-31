// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/setFeatures.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setFeatures';

const words: PartialTranslation<typeof ru> = {
    // The cards
    dictation: 'Magsalita, at lalabas ang text kung nasaan ang cursor.',
    meetings: 'Nire-record ang tawag at isinusulat ang napagkasunduan.',
    touch: 'Nagki-click at nagta-type sa screen ayon sa sinasabi mo.',
    needsAccess: 'Kailangan ng pahintulot',
    unfit: 'Hindi para sa computer na ito',
    unfit__mac: 'Hindi para sa Mac na ito',
    recordings: (n: number): string => (n > 0 ? `Mga recording: ${n}` : 'Wala pang recording'),

    // What a feature hears with
    auto: 'Awtomatiko',
    thisComputer: 'Sa computer na ito',
    thisComputer__mac: 'Sa Mac na ito',
    openPage: (page: string) => `Buksan ang “${page}”`,

    // Dictation
    moreDictation: 'Wika, recognition, mikropono, mga tunog, text input',
    hearing: 'Pandinig',
    sound: 'Tunog',
    input: 'Input',

    // Meeting notes
    moreMeetings: 'Tunog ng computer, wika, mikropono, uri ng notes',
    moreMeetings__mac: 'Tunog ng Mac, wika, mikropono, uri ng notes',
    recent: 'Kamakailan',
    all: (n: number) => `Lahat ng ${n}`,
    fewer: 'Mas kaunti',
    transcriptAndNotes: 'Transcript at notes',

    // ScreenWave
    moreTouch: 'Sino ang puwedeng tumawag dito, mga phone, notes para sa mga app',
    touchKey: 'Pindutin ito at sabihin ang gagawin.',
    change: 'Palitan',
    choose: 'Piliin',
    works: 'Paano ito gumagana',
    touchHearing: 'Pandinig',
    touchHearingSub: 'Kung ano ang nakakarinig sa iyo sa usapan, iyon din ang nakakarinig ng mga utos.',
    touchVoice: 'Boses ng mga sagot',
    touchVoiceSub: 'Ang ginagamit ni Deevi sa pagsagot.',
};

export default words;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const hi: PartialTranslation<typeof ru> = {
    appCrashedLog: 'विंडो: ऐप क्रैश हो गया',
    appCrashed: 'ऐप की विंडो क्रैश हो गई:',
    moduleNotHere: 'मॉड्यूल इस हब का नहीं है',
    noPlugin: 'मॉड्यूल कोई प्लगइन नहीं देता: export default definePlugin({…})',
    noPart: (part: string) => `ऐप में “${part}” नहीं है`,
    failed: 'काम नहीं बना',
    noTask: 'कोई काम नहीं',
    midiTooBig: 'फ़ाइल 256 KB से बड़ी है — यह कोई साधारण धुन नहीं है।',
    probeSilent: (id: string) => `ऐप ${id} की विंडो ने जवाब नहीं दिया`,
    frameTitle: (id: string) => `ऐप ${id} की विंडो`,
    reloadedItself: 'विंडो खुद रीलोड हो गई — बंद कर दी गई',
    notAFile: 'फ़ाइल नहीं है',
    asks: (id: string, title: string) => `“${id}” पूछता है: ${title}`,
    didNotOpen: 'विंडो नहीं खुली:',
    tileFailed: 'नहीं खुला',
};

export default hi;

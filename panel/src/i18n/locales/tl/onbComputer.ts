// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const tl: PartialTranslation<typeof ru> = {
    mic: {
        check: 'I-check',
        stop: 'Huminto',
        idle: 'Pindutin ang I-check at magsabi ng ilang salita.',
        listening: 'Naririnig kita. Magsabi ng kahit ano. Ipapakita ng bar kung gaano ka kahusay marinig.',
        heard: 'Malinaw kang naririnig. Walang nare-record kahit saan.',
        level: 'Antas ng tunog',
        unavailable: 'Hindi available ang mikropono dito.',
        output: 'Mga Speaker',
        outputSystem: 'Gaya sa system',
        listen: 'Makinig',
        chimed: 'Walang narinig na tunog? Pumili ng ibang Speaker.',
    },
    hello: {
        listening: 'Nakikinig…',
        keyOwn: 'Iyo mismo',
        keyPress: 'Pindutin ang mga key…',
        atTalk: 'para sa pag-uusap',
        atDictation: 'para sa Dictation',
        atTalkHint: 'Hawak ng pag-uusap ang key na ito',
        atDictationHint: 'Hawak ng Dictation ang key na ito',
        heard: 'Narinig',
        thought: 'Naisip',
        said: 'Sinabi',
        pendingHeard: 'Kilala ang sinasabi…',
        pendingThought: 'Nag-iisip…',
        pendingSaid: 'Binibigkas ang sagot…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'Gumagana ang lahat. Magsabi pa ng iba o tingnan ang mga halimbawa.',
        textOnly: 'Dumating ang sagot bilang text: hindi pa handa ang Boses.',
        notReady: 'Habang inihahanda ito, pwede ka nang magpatuloy.',
    },
    tools: {
        looking: 'Naghahanap ng mga tool sa computer na ito…',
        pluginRun: 'Takbohin',
        pluginCancel: 'Hindi ngayon',
        pluginRunning: 'Tumatakbo…',
        pluginByHand: 'Takbohin mo mismo ang mga ito sa terminal:',
        pluginElsewhere: (path: string) => `May alam na ang Claude Code na ibang DuoWave plugin, mula sa folder na ${path}. Tanggalin ito sa terminal gamit ang claude plugin uninstall duowave@duowave-local at claude plugin marketplace remove duowave-local, tapos i-install ito.`,
        copy: 'Kopyahin',
        copied: 'Nakopya',
    },
};

export default tl;

// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/ask.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/ask';

const tl: PartialTranslation<typeof ru> = {
    title: 'Itanong sa AI',
    aboutStation: 'Parehong Model at tools ng Speaker, pero wala ito.',
    aboutComputer: 'Parehong usapan pa rin gaya ng sa Boses, pero bilang text at kasama lahat ng mga nakakonektang server.',
    metaModel: 'model',
    meta: (model: string, provider: string, tools: number) => `${model}${provider ? ` · ${provider}` : ''} · MCP tools: ${tools}`,
    unreachable: 'Walang sagot ang DuoWave. Subukan ulit.',
    questionLabel: 'Tanong',
    placeholder: 'Halimbawa: ano ang meron kami ngayon sa Todoist?',
    ask: 'Itanong',
    restart: 'Ulitin',
    introStation:
        'Itanong ang itatanong mo sana sa Speaker: sasagot ang Model sa mga salita at, kung kailangan, tatawagin ang tools ng mga nakakonektang server. Hindi dito pinapatakbo ang mga command para mismo sa Speaker.',
    introComputer:
        'Itanong ang itatanong mo sana sa Boses: sasagot ang Model sa mga salita at, kung kailangan, tatawagin ang tools ng mga nakakonektang server. Pareho itong usapan sa button na “Sabihin”.',
    firstWord: (seconds: string) => `Unang salita sa loob ng ${seconds} s`,
    outsideText: 'text mula sa internet',
    waitingServer: 'Hinihintay ang server',

    sheet: {
        allow: 'Payagan',
        decline: 'Tanggihan',
        open: 'Buksan',
        keep: 'I-save sa Documents',
        details: 'Detalye',
        fewer: 'Itago ang detalye',
        always: 'Palaging payag',
        alwaysNote: 'Hindi na tatanong ulit ang ganitong hakbang.',
        savedHere: 'Na-save sa computer na ito',
        savedHere__mac: 'Na-save sa Mac na ito',
        allowed: 'Pinayagan',
        declined: 'Tinanggihan',
        failed: 'Hindi nagtagumpay',
        noAnswer: 'Walang dumating na sagot',
        later: 'Hindi ngayon',
        putOff: 'Pinagpaliban',
        unfold: (head: string) => `Buksan: ${head}`,
        /** Where the home lets no such yes: over the web, on a phone it was taken from. */
        onlyHome: 'Mapapayagan ito sa bahay, sa window ng DuoWave.',
        tapOnly: 'Sa tap lang',
        working: 'Pinapadala ang sagot…',
    },
};

export default tl;

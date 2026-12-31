// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Isang' : n} ${plural(n, { one: 'bagay', other: 'bagay' })}`;

const tl: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waiting === 1 ? 'naghihintay' : 'naghihintay'} sa iyo`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'isa' : running) : things(running)} ${running === 1 ? 'tumatakbo' : 'tumatakbo'}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Mga mabilis na setting` : `${name}. Mga mabilis na setting`;
    },
    waitingWord: (n: number) => (n === 1 ? 'naghihintay sa iyo' : 'naghihintay sa iyo'),
    runningWords: (n: number) => `${n} tumatakbo`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Higit pa',
    foldChanged: (n: number) => `Binago: ${n}`,
    backTo: (label: string) => `Bumalik: ${label}`,
    close: 'Isara',
    more: 'Pa',
    page: {
        title: 'Ang kit',
        lead: 'Ang bawat bahagi ay nakabatay sa mga board ng canvas na «Isang interface ng DuoWave». Ihambing sa mga ito.',
        buttons: 'Mga button',
        dark: 'I-save',
        plain: 'Kanselahin',
        outline: 'I-adjust',
        danger: 'Idiskonekta',
        busy: 'Sine-save',
        switches: 'Mga switch at pagpili',
        rows: 'Mga row',
        rowTitle: 'Pakikinig',
        rowSub: 'Kilalanin ang pananalita sa computer na ito',
        rowSub__mac: 'Kilalanin ang pananalita sa Mac na ito',
        works: 'gumagana',
        toggleTitle: 'Panatilihing gising ang computer',
        toggleSub: 'Tinatapos ng Agent ang mga trabaho habang wala ka. Maaari mamatay ang screen.',
        fields: 'Mga field',
        fieldLabel: 'Signature ng mensahe',
        search: 'Maghanap ng koneksyon',
        cards: 'Mga card',
        cardTitle: 'Balita tungkol sa Linux 6.18',
        cardSub: 'Binabasa ng Agent ang mga source: 4 sa 6',
        stop: 'Ihinto',
        progress: 'Mga source na nabasa',
        board: 'Board ng mga proyekto',
        boardPlan: [
            { text: 'Maghanap ng direktang morning flight', state: 'done' as const },
            { text: 'Tahimik na hotel sa tabing-dagat', state: 'working' as const },
            { text: 'Mesa para sa unang gabi', state: 'pending' as const },
            { text: 'Mag-book at magbayad', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Lena',
        windows: 'Mga window',
        openWindow: 'Magbukas ng window',
        openConfirm: 'Magtanong',
        windowTitle: 'Telegram',
        windowAbout: 'konektado',
        innerTitle: 'Saan magsulat',
        innerOpen: 'Magbukas ng window mula sa window',
        confirmTitle: 'Idiskonekta ang Telegram?',
        confirmText: 'Hindi na magsusulat sa iyo ang DuoWave at hindi na kukuha ng mga gawain mula doon. Maaari mo itong ikonekta ulit anumang oras.',
        chips: ['Normal', 'Mas maikli', 'Mas detalyado', 'May biro', 'Mas istrikto'],
        segments: ['Desk', 'List', 'Catalog'],
        filters: ['Lahat', 'Nasa Desk', 'Gawa mo'],
        chip: 'widget',
    },
};

export default tl;

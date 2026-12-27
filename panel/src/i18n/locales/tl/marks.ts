// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Markahan',
    ready: 'Tapos na',
    title: 'Mga marka',
    startOn: (title) => `Markahan sa “${title}”`,
    empty: 'Magturo ng lugar sa file at isulat kung ano ang gagawin doon. Dito naiipon ang mga marka.',
    none: 'Walang marka.',
    waiting: 'Hindi pa naipadala',
    sent: 'Naipadala na',
    count: (count) => `${count} ${plural(count, { one: 'marka', other: 'marka' })}`,
    inFiles: (count) => `sa ${count} ${plural(count, { one: 'file', other: 'file' })}`,
    send: 'I-send',
    sendAll: 'I-send lahat',
    toList: 'Idagdag sa listahan',
    drop: (n) => `Alisin ang marka ${n}`,
    more: (count) => `${count} pa`,

    // The place.
    mark: (n, words) => (words ? `Marka ${n}: ${words}` : `Marka ${n}`),
    fresh: 'Bagong marka',
    page: (page) => `Pahina ${page}`,
    cell: (cell) => `cell ${cell}`,
    cells: (from, to) => `mga cell ${from}–${to}`,
    part: 'Bahagi ng page',
    whole: 'Ang buong file',
    all: 'Buo',
    answerOf: (n) => `Sagot sa tanong ${n}`,
    secondOrWhole: 'Ang segundong ito o ang buong file',
    unpick: 'Alisin ang lugar',

    // The line.
    show: {
        picture: 'I-tap ang lugar sa litrato',
        first: 'I-tap ang lugar sa page',
        pdf: 'I-tap ang lugar sa page',
        page: 'I-tap ang lugar sa page',
        text: 'Pumili ng salita o talata',
        markdown: 'Pumili ng salita o talata',
        document: 'Pumili ng salita o talata',
        message: 'Pumili ng salita o talata',
        table: 'I-tap ang isang cell',
        film: 'I-tap ang frame o magsulat',
        sound: 'I-drag sa track',
    },
    here: 'Ano ang babaguhin dito?',
    toWhole: 'Ano ang gagawin sa buong file?',
    change: 'Baguhin ang marka',
    answer: 'Ang sagot mo',
    noRoom: {
        many: 'Hanggang 50 marka lang sa isang pagpapadala. I-send ang mga ito at magsimula ng bagong listahan.',
        long: 'Masyadong mahaba para sa isang marka, hanggang 1000 character lang.',
        all: 'Sobra na ang teksto sa mga marka. I-send ang mga ito at magsimula ng bagong listahan.',
    },

    // The track of a film or a sound.
    play: 'I-play',
    pause: 'I-pause',
    track: 'Oras',

    // The task that makes them.
    doing: 'Ginagawa ang mga pagbabago',

    // What became of it.
    states: { wait: 'Naghihintay', done: 'Tapos na', asks: 'Kailangan ng sagot', left: 'Hindi nagawa', said: 'Nasagot sa chat' },
    was: 'Dati',
    became: 'Ngayon',
    compare: 'Ihambing ang mga bersyon',
};

export default words;

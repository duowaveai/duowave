// Texts of the marks on photos, films, pages, documents and tables (marks/*, screens/marks.tsx;
// docs/plans/file-marks.md): a place and what to do there, the list before it is sent and what became of each.

import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/marks';

const en: Translation<typeof ru> = {
    // The window with the file.
    start: 'Mark',
    ready: 'Done',
    title: 'Marks',
    startOn: (title) => `Mark in “${title}”`,
    empty: 'Show a place in the file and write what to do with it. The marks gather here.',
    none: 'No marks.',
    waiting: 'Not sent yet',
    sent: 'Sent',
    count: (count) => `${count} ${plural(count, { one: 'mark', other: 'marks' })}`,
    inFiles: (count) => `in ${count} ${plural(count, { one: 'file', other: 'files' })}`,
    send: 'Send',
    sendAll: 'Send all',
    toList: 'Add to the list',
    drop: (n) => `Remove mark ${n}`,
    more: (count) => `${count} more`,

    // The place.
    mark: (n, words) => (words ? `Mark ${n}: ${words}` : `Mark ${n}`),
    fresh: 'New mark',
    page: (page) => `Page ${page}`,
    cell: (cell) => `cell ${cell}`,
    cells: (from, to) => `cells ${from}–${to}`,
    part: 'A part of the page',
    whole: 'The whole file',
    all: 'All',
    answerOf: (n) => `The answer to question ${n}`,
    secondOrWhole: 'This second or the whole file',
    unpick: 'Remove the place',

    // The line.
    show: {
        picture: 'Press a place in the photo',
        first: 'Press a place on the page',
        pdf: 'Press a place on the page',
        page: 'Press a place on the page',
        text: 'Select words or a paragraph',
        markdown: 'Select words or a paragraph',
        document: 'Select words or a paragraph',
        message: 'Select words or a paragraph',
        table: 'Press a cell',
        film: 'Press the frame or write',
        sound: 'Drag along the track',
    },
    here: 'What to change here?',
    toWhole: 'What to do with the whole file?',
    change: 'Change the mark',
    answer: 'Your answer',
    noRoom: {
        many: 'No more than 50 marks go at once. Send these and begin a new list.',
        long: 'Too long for one mark, up to 1000 characters fit.',
        all: 'There is already too much text in the marks. Send these and begin a new list.',
    },

    // The track of a film or a sound.
    play: 'Play',
    pause: 'Pause',
    track: 'Time',

    // The task that makes them.
    doing: 'Making the changes',

    // What became of it.
    states: { wait: 'Waiting', done: 'Done', asks: 'Needs an answer', left: 'Not done', said: 'Answered in the chat' },
    was: 'Before',
    became: 'After',
    compare: 'Compare the versions',
};

export default en;

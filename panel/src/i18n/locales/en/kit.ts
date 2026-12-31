// Texts: kit/* (the kit of the one interface, docs/plans/one-interface.md, stage 1).
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'One' : n} ${plural(n, { one: 'thing', other: 'things' })}`;

const en: Translation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waiting === 1 ? 'waits' : 'wait'} for you`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'one' : running) : things(running)} ${running === 1 ? 'runs' : 'run'}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Quick settings` : `${name}. Quick settings`;
    },
    waitingWord: (n: number) => (n === 1 ? 'waits for you' : 'wait for you'),
    runningWords: (n: number) => `${n} running`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'More',
    foldChanged: (n: number) => `Changed: ${n}`,
    backTo: (label: string) => `Back: ${label}`,
    close: 'Close',
    more: 'More',
    page: {
        title: 'The kit',
        lead: 'Every part is drawn from the boards of the canvas «One DuoWave interface». Compare with them.',
        buttons: 'Buttons',
        dark: 'Save',
        plain: 'Cancel',
        outline: 'Adjust',
        danger: 'Disconnect',
        busy: 'Saving',
        switches: 'Switches and choices',
        rows: 'Rows',
        rowTitle: 'Hearing',
        rowSub: 'Recognises speech on this computer',
        rowSub__mac: 'Recognises speech on this Mac',
        works: 'works',
        toggleTitle: 'Keep the computer awake',
        toggleSub: 'The agent finishes its works while you are away. The screen may turn off.',
        fields: 'Fields',
        fieldLabel: 'Message signature',
        search: 'Find a connection',
        cards: 'Cards',
        cardTitle: 'News about Linux 6.18',
        cardSub: 'The agent reads the sources: 4 of 6',
        stop: 'Stop',
        progress: 'Sources read',
        board: 'Projects board',
        boardPlan: [
            { text: 'Find direct morning flights', state: 'done' as const },
            { text: 'A quiet hotel by the sea', state: 'working' as const },
            { text: 'A table for the first evening', state: 'pending' as const },
            { text: 'Book and pay', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Lena',
        windows: 'Windows',
        openWindow: 'Open a window',
        openConfirm: 'Ask',
        windowTitle: 'Telegram',
        windowAbout: 'connected',
        innerTitle: 'Where to write',
        innerOpen: 'Open a window from the window',
        confirmTitle: 'Disconnect Telegram?',
        confirmText: 'DuoWave will stop writing to you and taking tasks from there. You can connect it again at any time.',
        chips: ['Usual', 'Shorter', 'More detail', 'With jokes', 'Stricter'],
        segments: ['Desk', 'List', 'Catalog'],
        filters: ['All', 'On the desk', 'Made by you'],
        chip: 'widget',
    },
};

export default en;

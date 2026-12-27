// German: a draft by scripts/i18n/draft-panel.mjs from en/marks.ts (a person who checked it writes «// checked» here).

import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/marks';

const words: PartialTranslation<typeof ru> = {
    // The window with the file.
    start: 'Markieren',
    ready: 'Fertig',
    title: 'Markierungen',
    startOn: (title) => `In „${title}“ markieren`,
    empty: 'Zeigen Sie eine Stelle in der Datei und schreiben Sie, was damit geschehen soll. Die Markierungen sammeln sich hier.',
    none: 'Keine Markierungen.',
    waiting: 'Noch nicht gesendet',
    sent: 'Gesendet',
    count: (count) => `${count} ${plural(count, { one: 'Markierung', other: 'Markierungen' })}`,
    inFiles: (count) => `in ${count} ${plural(count, { one: 'Datei', other: 'Dateien' })}`,
    send: 'Senden',
    sendAll: 'Alle senden',
    toList: 'Zur Liste',
    drop: (n) => `Markierung ${n} entfernen`,
    more: (count) => `${count} weitere`,

    // The place.
    mark: (n, words) => (words ? `Markierung ${n}: ${words}` : `Markierung ${n}`),
    fresh: 'Neue Markierung',
    page: (page) => `Seite ${page}`,
    cell: (cell) => `Zelle ${cell}`,
    cells: (from, to) => `Zellen ${from}–${to}`,
    part: 'Ein Teil der Seite',
    whole: 'Die ganze Datei',
    all: 'Ganz',
    answerOf: (n) => `Antwort auf Frage ${n}`,
    secondOrWhole: 'Diese Sekunde oder die ganze Datei',
    unpick: 'Stelle verwerfen',

    // The line.
    show: {
        picture: 'Tippen Sie auf eine Stelle im Foto',
        first: 'Tippen Sie auf eine Stelle der Seite',
        pdf: 'Tippen Sie auf eine Stelle der Seite',
        page: 'Tippen Sie auf eine Stelle der Seite',
        text: 'Wörter oder Absatz auswählen',
        markdown: 'Wörter oder Absatz auswählen',
        document: 'Wörter oder Absatz auswählen',
        message: 'Wörter oder Absatz auswählen',
        table: 'Tippen Sie auf eine Zelle',
        film: 'Bild antippen oder schreiben',
        sound: 'Ziehen Sie auf der Spur',
    },
    here: 'Was soll sich hier ändern?',
    toWhole: 'Was soll mit der ganzen Datei geschehen?',
    change: 'Markierung ändern',
    answer: 'Ihre Antwort',
    noRoom: {
        many: 'Auf einmal gehen höchstens 50 Markierungen. Senden Sie diese und beginnen Sie eine neue Liste.',
        long: 'Zu lang für eine Markierung, höchstens 1000 Zeichen passen.',
        all: 'In den Markierungen steht schon zu viel Text. Senden Sie diese und beginnen Sie eine neue Liste.',
    },

    // The track of a film or a sound.
    play: 'Abspielen',
    pause: 'Pause',
    track: 'Zeit',

    // The task that makes them.
    doing: 'Änderungen laufen',

    // What became of it.
    states: { wait: 'Wartet', done: 'Erledigt', asks: 'Braucht eine Antwort', left: 'Nicht erledigt', said: 'Im Chat beantwortet' },
    was: 'Vorher',
    became: 'Nachher',
    compare: 'Versionen vergleichen',
};

export default words;

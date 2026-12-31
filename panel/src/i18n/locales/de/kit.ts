// German: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Eine' : n} ${plural(n, { one: 'Aufgabe', other: 'Aufgaben' })}`;
const waits = (n: number) => plural(n, { one: 'wartet', other: 'warten' });
const runs = (n: number) => plural(n, { one: 'läuft', other: 'laufen' });

const de: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waits(waiting)} auf Sie`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'eine' : running) : things(running)} ${runs(running)}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Schnelleinstellungen` : `${name}. Schnelleinstellungen`;
    },
    waitingWord: (n: number) => `${waits(n)} auf Sie`,
    runningWords: (n: number) => `${n} ${runs(n)}`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'Mehr',
    foldChanged: (n: number) => `Geändert: ${n}`,
    backTo: (label: string) => `Zurück: ${label}`,
    close: 'Schließen',
    more: 'Mehr',
    page: {
        title: 'Der Baukasten',
        lead: 'Jedes Teil ist nach den Tafeln des Canvas „Ein DuoWave-Interface“ gezeichnet. Vergleichen Sie damit.',
        buttons: 'Knöpfe',
        dark: 'Speichern',
        plain: 'Abbrechen',
        outline: 'Anpassen',
        danger: 'Trennen',
        busy: 'Speichert',
        switches: 'Schalter und Auswahl',
        rows: 'Zeilen',
        rowTitle: 'Hören',
        rowSub: 'Erkennt Sprache auf diesem Computer',
        rowSub__mac: 'Erkennt Sprache auf diesem Mac',
        works: 'Aufgaben',
        toggleTitle: 'Den Computer wach halten',
        toggleSub: 'Der Agent erledigt seine Aufgaben, während Sie weg sind. Der Bildschirm darf ausgehen.',
        fields: 'Felder',
        fieldLabel: 'Nachrichtenunterschrift',
        search: 'Verbindung finden',
        cards: 'Karten',
        cardTitle: 'Nachrichten zu Linux 6.18',
        cardSub: 'Der Agent liest die Quellen: 4 von 6',
        stop: 'Stopp',
        progress: 'Quellen gelesen',
        board: 'Projekttafel',
        boardPlan: [
            { text: 'Direkte Flüge am Morgen finden', state: 'done' as const },
            { text: 'Ein ruhiges Hotel am Meer', state: 'working' as const },
            { text: 'Ein Tisch für den ersten Abend', state: 'pending' as const },
            { text: 'Buchen und bezahlen', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Lena',
        windows: 'Fenster',
        openWindow: 'Fenster öffnen',
        openConfirm: 'Fragen',
        windowTitle: 'Telegram',
        windowAbout: 'verbunden',
        innerTitle: 'Wohin schreiben',
        innerOpen: 'Ein Fenster aus dem Fenster öffnen',
        confirmTitle: 'Telegram trennen?',
        confirmText: 'DuoWave schreibt Ihnen dann nicht mehr und nimmt von dort keine Aufgaben mehr an. Sie können es jederzeit wieder verbinden.',
        chips: ['Üblich', 'Kürzer', 'Ausführlicher', 'Mit Witzen', 'Strenger'],
        segments: ['Startbildschirm', 'Liste', 'Katalog'],
        filters: ['Alle', 'Auf dem Startbildschirm', 'Von Ihnen gemacht'],
        chip: 'Widget',
    },
};

export default de;

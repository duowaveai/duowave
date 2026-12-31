// German: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const de: PartialTranslation<typeof ru> = {
    title: (name: string) => `DuoWave läuft bereits auf dem Lautsprecher „${name}“`,
    about: 'Der Lautsprecher antwortet selbst, auch wenn der Computer schläft. Dieser Computer kann ihm helfen, solange er eingeschaltet ist: Sprache erkennen, Antworten sprechen, schwere Aufgaben übernehmen, Sicherungen der Einstellungen aufbewahren. Sie können DuoWave später auf den Computer verschieben: „Einstellungen“ → Seite des Lautsprechers → „Anderen Hub wählen“.',
    about__mac: 'Der Lautsprecher antwortet selbst, auch wenn der Mac schläft. Dieser Mac kann ihm helfen, solange er eingeschaltet ist: Sprache erkennen, Antworten sprechen, schwere Aufgaben übernehmen, Sicherungen der Einstellungen aufbewahren. Sie können DuoWave später auf den Mac verschieben: „Einstellungen“ → Seite des Lautsprechers → „Anderen Hub wählen“.',
    help: 'Computer als Turbo des Lautsprechers',
    help__mac: 'Mac als Turbo des Lautsprechers',
    moreStations: (names: string) => `Weitere Lautsprecher mit DuoWave: ${names}.`,
};

export default de;

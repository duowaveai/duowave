// German: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const words: PartialTranslation<typeof ru> = {
    title: 'Sagen',
    stationOnline: 'Lautsprecher online',
    stationOffline: 'Lautsprecher offline',
    placeholder: 'Was soll er sagen?',
    inputLabel: 'Text zum Sagen',
    sendLabel: 'Sagen',
    said: 'Der Lautsprecher hat es gesagt.',
    noAnswer: 'Der Lautsprecher hat nicht geantwortet. Vielleicht ist er gerade beschäftigt, versuchen Sie es noch einmal.',
    noSession: 'Keine aktive Verbindung zum Lautsprecher.',
    failed: 'Das hat nicht geklappt. Versuchen Sie es noch einmal.',
    voiceLabel: 'Mit wessen Stimme',
    voiceOwn: 'Stimme der Figur',
    voiceAlice: 'Lautsprecher',
    onStation: 'Es wird auf dem Lautsprecher abgespielt.',
    onComputer: 'Es wird auf diesem Computer abgespielt.',
    onComputer__mac: 'Es wird auf diesem Mac abgespielt.',
    saying: 'Sage…',
    saidHere: 'Gesagt.',
    noOwnVoiceHere: 'Dieser Computer hat keine eigene Stimme. Wählen Sie eine unter „Einstellungen“ → „Deevi“.',
    noOwnVoiceHere__mac: 'Dieser Mac hat keine eigene Stimme. Wählen Sie eine unter „Einstellungen“ → „Deevi“.',
    rowTitle: 'Einen Text sagen',
    rowSub: 'DuoWave sagt, was Sie schreiben',
};

export default words;

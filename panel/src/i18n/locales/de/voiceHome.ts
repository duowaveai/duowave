// German: a draft by scripts/i18n/draft-panel.mjs from en/voiceHome.ts (a person who checked it writes «// checked» here).
// rows of the own voice) and of «a voice is waiting» on any screen (voice/pending-voice.tsx).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/voiceHome';

const words: PartialTranslation<typeof ru> = {
    pageVoice: 'Stimme',
    pageVoiceSub: 'Wer spricht, das Modell, Ihre eigene Stimme',
    pageHearing: 'Hören',
    pageHearingSub: 'Wer zuhört, das Modell, das Wort',

    waitTitle: 'Stimme wartet',
    waitPill: (name: string) => `${name} wartet auf Ihre Entscheidung`,
    waitPillFailed: (name: string) => `${name}: die Stimme ist nicht gestartet`,
    waitPillModel: (name: string, model: string) => `${name}: installiere ${model}`,
    waitPillAnyModel: (name: string) => `${name}: installiere das Stimmmodell`,
    waitPillBackup: (name: string) => `${name}: installiere eine Ersatzstimme`,
    backupCant: (name: string) => `Die Stimme von ${name} läuft auf diesem Computer nicht.`,
    backupCant__mac: (name: string) => `Die Stimme von ${name} läuft auf diesem Mac nicht.`,
    backupInstall: (name: string, voice: string) => `Installiere die Ersatzstimme ${voice}. Hier spricht ${name} mit ihr.`,
    backupChip: (name: string) => `${name} · Ersatzstimme`,
    waitPillFile: (name: string) => `${name}: lade die Stimme herunter`,
    waitPillImprint: (name: string) => `${name}: nehme die Stimme auf`,
    waitPillPercent: (line: string, percent: number) => `${line} · ${percent} %`,
    waitDot: 'Eine Stimme wartet auf Ihre Entscheidung',
    waitOn: (computer: string) => `auf „${computer}“`,
    waitMeanwhile: 'Bis Sie antworten, spricht die bisherige Stimme.',
    waitLater: 'Später entscheiden',
    waitAdminOnly: 'Der Besitzer kann antworten.',

    modelTitle: (name: string) => `Stimmmodell von „${name}“`,
    modelSub: (computer: string) => `Klingt auf „${computer}“`,
    modelNow: (engine: string, state: string) => `Jetzt ${engine}, ${state}`,
    modelApply: (engine: string) => `Wechseln zu ${engine}`,
    modelApplied: 'Die Auswahl ist gespeichert: Das Modell wird auf dem Computer installiert, und die Stimme schaltet von selbst um.',
    modelAway: 'Der Computer mit der Stimme ist offline. Das Modell können Sie auswählen, sobald er wieder da ist.',
    modelNone: 'Auf dem Computer gibt es kein Modell, auf dem diese Stimme klingen kann, darum spricht die Ersatzstimme.',
    modelNoRoom: (list: string, free: string) => `Diese passen nicht auf die Festplatte: ${list}. ${free} GB frei.`,
    ownHereOnly: 'Die eigene Stimme wird auf dem Turbo-Computer aufgenommen. Öffnen Sie DuoWave dort: „Einstellungen“ → „Deevi“.',

    ownRowSub: 'Eine Stimme aus Ihrer Aufnahme',
    ownCount: (n: number) => `Aufgenommene Stimmen: ${n}`,
    ownCreate: 'Eigene Stimme erstellen',

    computerVoices: 'Computerstimmen',
    computerHearing: 'Computer-Hören',

    wordTitle: 'Aktivierungswort',
    wordsTitle: 'Wörter',
    wordIs: (word: string) => `Reagiert auf „${word}“.`,
    wordDefault: (word: string) => `Reagiert auf „${word}“, wie ab Werk.`,
    wordAbout: 'Ein eigenes Wort kommt mit einer Figur. Wörter gibt es noch nicht, Sie finden sie im Katalog.',
    wordAboutMany: 'Er hört auf ein Wort: Schalten Sie ein anderes ein, wird das bisherige ausgeschaltet. Ein ausgeschaltetes Wort belegt keinen Speicher des Lautsprechers.',
    wordAliceOnly: (word: string) => `Nur „${word}“`,
    wordListening: 'Hört zu',
    wordOff: 'Aus',
    wordTurnOn: 'Einschalten',
    wordTurnOff: 'Ausschalten',
    wordFind: 'Wort finden',
    wordRemoveAll: 'Alle Wörter entfernen',
    wordRemoveAllTitle: 'Alle Wörter entfernen?',
    wordRemoveAllText: 'Die Wörter werden vom Lautsprecher gelöscht und geben Arbeitsspeicher und Speicherplatz frei. Der Lautsprecher reagiert dann auf sein eigenes Wort. Die Wörter können Sie aus dem Katalog zurückholen.',
    wordOpen: 'Figur auswählen',

    briefTitle: 'Stimme und Hören',
    briefVoice: 'Stimme',
    briefHearing: 'Hören',
    briefVoiceAbout: 'Wer spricht, das Modell, Ihre eigene Stimme',
    briefHearingAbout: 'Das Erkennungsmodell',

    onbOwnTitle: 'Oder Ihre eigene Stimme',
    onbOwnAbout: 'Der Lautsprecher kann mit Ihrer Stimme antworten: Lesen Sie eine Minute Text laut vor, und die Stimme ist in einer Minute fertig.',
    onbOwnCreate: 'Eigene Stimme erstellen',
    onbOwnOn: 'Fertig: Der Lautsprecher spricht mit Ihrer Stimme.',
    onbOwnStationMissed: (problem: string) => `Die Stimme ist fertig, aber der Lautsprecher hat nicht umgeschaltet: ${problem}. Schalten Sie ihn unter „Einstellungen“ → „Deevi“ um.`,
};

export default words;

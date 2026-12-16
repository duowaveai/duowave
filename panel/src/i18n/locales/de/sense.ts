// German: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const words: PartialTranslation<typeof ru> = {
    reading: 'Lese…',
    // «How it learns»
    learnTitle: 'Wie es lernt',
    learn: 'Nachts lernen',
    learnAbout:
        'Nachts sieht der Schlaf im Ereignisprotokoll nach, wo Sie Sense oder das Gesprächsfenster korrigiert haben, und findet Beispiele und Schwellen-Änderungen — nach einfachen Regeln, ohne Modell. Eine Nacht kann jetzt in Gedächtnis → Schlaf gestartet werden.',
    learnOff: 'Aus: Sense entscheidet, wie im Code steht.',
    apply: 'Selbst anwenden',
    applyAbout: 'Was eine Nacht findet, wird sofort genutzt und kann hier entfernt werden. Aus — jedes wartet auf „Annehmen“.',
    onlySee: 'Nur wer die Einstellungen ändern darf, kann das ändern.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Wartet auf Entscheidung · ${n}`,
    waitingAbout: 'Bis es angenommen ist, nutzt Sense es nicht.',
    accept: 'Annehmen',
    reject: 'Ablehnen',
    acceptAll: 'Alle annehmen',
    rejectAll: 'Alle ablehnen',
    // «In use»
    inUseTitle: 'In Gebrauch',
    noneInUse: 'Noch nichts: Sense entscheidet, wie im Code steht.',
    remove: 'Entfernen',
    reset: 'Zurücksetzen wie vorher',
    resetTitle: 'Zurücksetzen wie vorher?',
    resetText:
        'Alle Beispiele und Schwellen-Änderungen, die jetzt in Gebrauch sind, verschwinden, und Sense entscheidet wieder, wie im Code steht. Was auf eine Entscheidung wartet, bleibt.',
    resetOk: 'Zurücksetzen',
    // An example
    forSense: 'Sense',
    forWindow: 'Gesprächsfenster',
    rights: {
        self: 'selbst antworten',
        new: 'eine neue Aufgabe für den Agenten',
        work: 'zu der Aufgabe, um die es geht',
        take: 'dem Zuhause gesagt: nimm es',
    },
    whys: {
        undone: 'die Aufgabe wurde sofort gestoppt',
        moved: 'die Wörter wurden in eine andere Aufgabe verschoben',
        gave_away: 'das Gesicht gab die Aufgabe selbst ab',
        asked_agent: 'der Agent wurde gebeten',
        again: 'mit dem Aktivierungswort wiederholt',
    },
    // Thresholds
    thresholdsTitle: 'Schwellen',
    thresholdsAbout:
        'Eine Nacht verschiebt eine Schwelle um höchstens 0,05 und erst nach 20 Entscheidungen seit ihrer letzten Änderung: falsche Treffer darüber heben sie, korrigierte „selbst“-Antworten knapp darunter senken sie.',
    keys: {
        agent: 'Dem Agenten geben',
        small: (lang: string) => `Kleines Modell · ${lang}`,
        seat: (lang: string) => `Sense-Platz · ${lang}`,
    },
    keyAbout: {
        agent: 'Wie sicher Sense sein muss, um eine Aufgabe selbst dem Agenten zu geben.',
        small: 'Wie sicher das kleine Modell sein muss, damit seine Antwort gilt.',
        seat: 'Wie sicher das Modell des Sense-Platzes sein muss, damit seine Antwort gilt.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · im Code ${code}` : `${now}, wie im Code`),
    bounds: (min: string, max: string) => `von ${min} bis ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `falsch über der Schwelle: ${wrong}, korrigiert darunter: ${missed}, Entscheidungen: ${decisions}`,
    removeMove: (then: string) => `Entfernen — zurück auf ${then}`,
    // «Last 7 days»
    weekTitle: 'Letzte 7 Tage',
    weekAbout: 'Aus dem Ereignisprotokoll.',
    picks: 'Wohin die Wörter gingen',
    by: {
        sense: 'Sense',
        face: 'Das Gesicht',
        reader: 'Phrasen-Erkennung',
        rules: 'Regeln',
    },
    decisions: 'Sense-Entscheidungen',
    corrections: 'Korrekturen',
    moved: 'Wörter verschoben',
    receipts: '„Erledigt“ gesagt ohne Beleg',
    offers: 'Dem Agenten zu geben angeboten',
    offersLine: (yes: number, no: number, late: number) => `ja ${yes} · nein ${no} · zu spät ${late}`,
    window: 'Gesprächsfenster',
    windowLine: (taken: number, dropped: number, missed: number) => `genommen ${taken} · nicht genommen ${dropped} · zu Unrecht ${missed}`,
};

export default words;

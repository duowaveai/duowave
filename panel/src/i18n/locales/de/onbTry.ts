// German: a draft by scripts/i18n/draft-panel.mjs from en/onbTry.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbTry';

const de: PartialTranslation<typeof ru> = {
    title: 'Sagen Sie mal',
    howComputer: 'Sagen Sie es selbst oder tippen Sie auf eine Zeile — ich zeige, wie es aussieht. Während DuoWave arbeitet, können Sie weiterreden.',
    howStation: 'Sagen Sie es dem Lautsprecher — das Ergebnis erscheint hier, auf dem Startbildschirm. Tippen Sie auf eine Zeile, um zu sehen, wie es aussieht.',
    wake: { station: 'das Wort des Lautsprechers', computer: 'Deevi' },
    readyTitle: 'Noch ist nicht alles bereit',
    setupInstalling: (title: string, done: number, total: number) => `${title} wird noch installiert: ${done} von ${total} fertig.`,
    setupWakeMeanwhile: (wake: string) => `Sagen Sie unterdessen „${wake}“.`,
    setupWordWaits: (word: string) => `Das Wort „${word}“ funktioniert, sobald Sie Denken wählen: Es wird nur im Modus „Lautsprecher + Ihre KI“ gehört.`,
    setupNoThinking: (name: string) => `Die Figur „${name}“ ist gewählt, aber vorerst antwortet der Lautsprecher. Sie spricht, sobald Sie Denken wählen.`,
    setupVoiceAway: (name: string) => `Die Stimme von „${name}“ kommt nur von einem Turbo-Computer. Solange es keinen gibt, antwortet die Stimme des Lautsprechers.`,
    ask: (name: string, text: string) => `„${name}, ${text}“`,

    keyAlt: '⌥',
    keySpace: 'Leertaste',
    keyBody: 'Gedrückt halten und reden, loslassen — DuoWave denkt. Oder die Limette-Taste im Dock.',
    stationChip: (name: string) => `„${name}, …“`,
    stationBody: 'Reden Sie wie gewohnt mit dem Lautsprecher. Was erledigt wird, erscheint hier, auf dem Startbildschirm.',

    stageLabel: 'Wie es abläuft',
    again: 'Noch mal',

    demos: {
        widget: { phrase: 'mach ein Widget mit dem Dollar Kurs', kind: 'ein Widget in einer Minute — danach reden Sie mit ihm' },
        game: { phrase: 'mach ein Spiel — eine Neon-Schlange', kind: 'ein Spiel aus einer Beschreibung — öffnet in einem Fenster' },
        search: { phrase: 'finde, was im Kino läuft', kind: 'Websuche — geantwortet wird per Stimme und Karte' },
        memory: { phrase: 'merk dir: Mia ist allergisch gegen Nüsse', kind: 'Gedächtnis — gemeinsam für alle Figuren' },
        links: { phrase: 'was weißt du über Mia?', kind: 'Verknüpfungen — wer ist wem was' },
        sleep: {
            phrase: 'was hast du über Nacht herausgefunden?',
            phraseStation: 'was hast du über Nacht herausgefunden?',
            kind: 'Schlaf — nachts räumt DuoWave auf',
        },
    },

    status: {
        hearing: 'Höre…',
        busy: 'Arbeite, Sie können weiterreden',
        done: 'Fertig',
        thinking: 'Denke…',
        asleep: 'Schläft · träumt',
        awake: 'Wach',
        station: (status: string) => `Lautsprecher · ${status.toLowerCase()}`,
    },

    widget: {
        drawing: 'Neues Widget · zeichne…',
        name: 'Dollar-Kurs',
        kind: 'Widget',
        price: '92,40 ₽',
        change: '▲ 0,3 % heute',
        euro: '€',
        euroPrice: '99,80 ₽',
        euroChange: '▼ 0,1 %',
        making: 'Mache das Widget „Dollar-Kurs“…',
        ready: 'Fertig. Auf den Startbildschirm legen?',
        toDesk: 'Auf den Startbildschirm',
        tryOn: 'Ausprobieren',
        landed: 'Das Widget ist auf dem Startbildschirm. Jetzt können Sie mit ihm reden.',
        talk: 'füg den Euro hinzu und sag mir, wenn der Dollar über 95 steigt',
        watch: 'Euro hinzugefügt. Ich passe auf: Ich sage Bescheid, wenn der Dollar über 95 ₽ steigt',
        helpTitle: 'Mit dem Widget können Sie reden',
        help1: 'wie ist der Kurs gerade?',
        help1Tail: ' — eine gesprochene Antwort aus frischen Daten',
        help2: 'mach es größer',
        help2Tail: ' — baut das Widget neu: die neue Version landet in etwa einer Minute auf dem Startbildschirm',
        help3: 'stell es zurück',
        help3Tail: ' — holt die vorherige Version zurück',
        helpNote: 'Der Kurs aktualisiert sich von selbst; die gesprochene Antwort nutzt frische Daten.',
    },

    game: {
        workshop: 'Werkstatt · Neon-Schlange',
        codeComment: '// 20×20-Feld, die Schlange wächst vom Futter',
        todo1: '20×20-Feld und Futter',
        todo2: 'Steuerung mit Pfeiltasten',
        todo3: 'Punkte und Rekord',
        todoCheck: 'Prüfe, ob alles funktioniert…',
        name: 'Neon-Schlange',
        score: 'Punkte 3 · Rekord 12',
        keys: 'Pfeile zum Steuern, Leertaste für Pause',
        making: 'Mache das Spiel „Neon-Schlange“…',
        done: 'Fertig: Das Spiel ist in den Apps.',
        play: 'Spielen',
    },

    search: {
        searching: 'Suche im Web…',
        source1: 'Stadtprogramm',
        source2: 'Kino-Websites',
        source3: 'Zuschauerbewertungen',
        note: 'Schalten Sie die Websuche in Apps → Verbindungen ein: Exa oder Apify — oder wählen Sie ein Modell mit Suche.',
        title: 'Jetzt im Kino',
        sources: '3 Quellen · Exa',
        film1: '„Stiller Hafen“',
        film1About: 'Drama · 2 Std. 05 Min.',
        film2: '„Der Sternenpostbote“',
        film2About: 'Animation · 1 Std. 32 Min.',
        film3: '„Letzte Fähre“',
        film3About: 'Thriller · 1 Std. 58 Min.',
        reply: '„Drei Filme laufen gerade. Soll ich von einem erzählen?“',
        suggest: 'Daraus ein Widget „Kinoprogramm“ machen?',
        make: 'Machen',
    },

    memory: {
        saved: 'Gemerkt: Mia ist allergisch gegen Nüsse',
        undo: 'Rückgängig',
        ask: 'was koche ich zum Abendessen?',
        reply: '„Nudeln mit Gemüse und Käse — ohne Nüsse, das kann Mia essen. Soll ich das Rezept schicken?“',
        homeTitle: 'Das Gedächtnis lebt in Ihrem Zuhause',
        homeBody:
            'Es wird auf dem Lautsprecher oder dem Computer gespeichert und sortiert, nicht in der Cloud von jemand anderem. Ein Cloud-Modell bekommt nur, was es für die Antwort braucht — das sehen Sie im Gedächtnis-Fenster. Damit gar nichts rausgeht, wählen Sie ein Modell auf dem Computer.',
        homeNote: 'Das Gedächtnis ist gemeinsam für alle Figuren im Zuhause. Jeder Eintrag lässt sich löschen — „vergiss die Nüsse“.',
    },

    links: {
        main: 'Mia · Tochter',
        allergy: 'Nussallergie · neu',
        brother: 'Bruder — Pete',
        cat: 'Kater Peach',
        birthday: 'Geburtstag — 3. März',
        infer: 'Vermutung: steht unter der Woche um 7 auf',
        why: 'warum: Wecker um 7:00 fünf Tage in Folge',
        reply: '„Mia ist Ihre Tochter, sie ist allergisch gegen Nüsse. Ihr Bruder ist Pete, die Katze heißt Peach, ihr Geburtstag ist am 3. März.“',
        more: 'Verknüpfungen — wer ist wem was, mit Daten. Violett ist eine Vermutung: Im Gedächtnis-Fenster annehmen oder ablehnen.',
    },

    sleep: {
        time: '04:00 · zu Hause schlafen alle',
        dream: 'DuoWave träumt: geht den Tag durch.',
        row1: 'Wiederholungen zusammengeführt: „Mia isst keine Nüsse“ und „Mia hat eine Allergie“',
        row2: 'Pete ist auf eine neue Schule gewechselt — die alte mit Datum geschlossen',
        row3: '„Am Freitag“ wurde ein Datum: 21. November',
        row4: 'Die Zusammenfassung des Tages ins Tagebuch geschrieben',
        title: 'Über Nacht',
        where: 'Gedächtnis-Fenster',
        summary: '2 Wiederholungen zusammengeführt · 1 Fakt veraltet · ein Datum statt „am Freitag“',
        infer: 'Vermutung: freitags gibt es Pizza',
        accept: 'Annehmen',
        reject: 'Ablehnen',
        note: 'Der Schlaf bleibt aus, bis Sie ihn einschalten: Gedächtnis → Einstellungen. Jede nächtliche Änderung lässt sich rückgängig machen.',
    },

    phone: {
        widget: {
            title: 'Das Widget „Dollar-Kurs“ ist auf dem Startbildschirm',
            body: 'Danach reden Sie mit ihm: „wie ist der Kurs gerade?“, „füg den Euro hinzu“, „mach es größer“.',
            grey: '',
        },
        game: {
            title: 'Das Spiel ist in den Apps',
            body: 'Öffnet auf dem Telefon mit Wischsteuerung. Zum Ändern — „mach die Schlange schneller“.',
            grey: '',
        },
        search: {
            title: 'Eine Karte „Jetzt im Kino“',
            body: 'Drei Filme mit Genre und Länge, plus eine gesprochene Antwort.',
            grey: 'Schalten Sie die Websuche in Apps → Verbindungen ein: Exa oder Apify — oder ein Modell mit Suche.',
        },
        memory: {
            title: 'Gemerkt',
            body: 'Später bekommt „was koche ich zum Abendessen?“ eine Antwort ohne Nüsse.',
            grey: 'Das Gedächtnis lebt im Zuhause, auf dem Lautsprecher oder dem Computer. Ein Cloud-Modell bekommt nur, was die Antwort braucht.',
        },
        links: {
            title: 'Mia — Tochter',
            body: 'Nussallergie · Bruder Pete · Kater Peach · Geburtstag 3. März. Vermutung: steht unter der Woche um 7 auf.',
            grey: '',
        },
        sleep: {
            title: 'Über Nacht',
            body: '2 Wiederholungen zusammengeführt, 1 Fakt veraltet, „am Freitag“ wurde ein Datum. Die Vermutung „freitags gibt es Pizza“ — annehmen oder ablehnen.',
            grey: 'Der Schlaf bleibt aus, bis Sie ihn einschalten: Gedächtnis → Einstellungen.',
        },
    },
};

export default de;

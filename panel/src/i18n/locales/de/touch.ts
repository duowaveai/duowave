// German: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'Schritt', other: 'Schritten' });

const de: PartialTranslation<typeof ru> = {
    reading: 'Lese…',
    notHere: 'Die Bildschirmsteuerung funktioniert in der DuoWave-App auf einem Mac mit Apple silicon.',

    // Model
    modelSection: 'Modell',
    modelTitle: 'Dexter-1',
    phaseOff: 'Aus',
    phaseMissing: 'Nicht geladen',
    phaseInstalling: 'Lädt',
    phaseReady: 'Geladen, schläft bis zu einem Befehl',
    onDisk: (size: string) => `${size} auf dem Speicher`,
    phaseStarting: 'Startet',
    phaseRunning: 'Läuft',
    sleepTitle: 'Das Modell schläft ein',
    sleepSub: 'Ein schlafendes Modell gibt etwa 4,2 GB Arbeitsspeicher frei; der erste Befehl nach dem Schlaf wartet auf den Start, bis zu einer Minute.',
    sleepNeverSub: 'Das Modell schläft nie und belegt etwa 4,2 GB Arbeitsspeicher, dafür starten Befehle sofort.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Nach ${minutes} Min ohne Befehle` : `Nach ${minutes / 60} Std ohne Befehle`),
    sleepNever: 'Nie',
    phaseFailed: 'Nicht gestartet',
    download: (size: string) => `Laden, ${size}`,
    phaseOutdated: 'Eine neue Version ist da',
    update: (size: string) => `Aktualisieren, ${size}`,
    updateNote: (size: string) => `Eine neue Version von Dexter ist da. Das Modell ist bereits auf dem Speicher: Es werden nur seine Programme geladen, ${size}.`,
    cancel: 'Abbrechen',
    retry: 'Erneut versuchen',
    stepChecking: 'Computer wird geprüft',
    stepServer: 'Umgebung des Dexter-Servers wird eingerichtet',
    stepClient: 'Umgebung des Dexter-Clients wird eingerichtet',
    stepModel: (got: string, total: string) => `Modell wird geladen: ${got} von ${total}`,
    stepVerifying: 'Dateien werden geprüft',
    downloadNote: (size: string) =>
        `Es werden nur Dexter-1 und seine Umgebung geladen, ${size}. Hören, Stimme und Denken bleiben die bereits in DuoWave gewählten. Während das Modell arbeitet, belegt es etwa 4,2 GB Arbeitsspeicher; ohne Befehle schläft es ein, wann – wird unten gewählt.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB Arbeitsspeicher`,
    machineChip: 'Mac',
    checkAgain: 'Erneut prüfen',
    notThisMac: 'Nicht auf diesem Computer: Für die Bildschirmsteuerung braucht es einen Mac mit Apple silicon.',
    lowMemory: 'Zu wenig Arbeitsspeicher: Es braucht 8 GB oder mehr.',
    tightOn: 'Trotzdem einschalten',
    tightText: (memory: number) => `Der Arbeitsspeicher ist knapp, ${memory} GB: Die Bildschirmsteuerung startet, aber anderen Programmen wird es eng.`,
    paused: 'Der Dexter-Server ist dreimal in fünf Minuten abgestürzt und wartet.',
    remove: 'Modell entfernen',
    removeAsk: 'Das Modell Dexter-1 entfernen?',
    removeText: 'Das Modell und seine Umgebung werden entfernt. Zurück bringt sie nur ein neues Laden.',

    // Permissions
    permissionsSection: 'macOS-Berechtigungen',
    accessibility: 'Bedienungshilfen',
    accessibilitySub: 'In anderen Programmen klicken und tippen.',
    screen: 'Bildschirmaufnahme',
    screenSub: 'Den Bildschirm sehen, um zu wissen, wo geklickt wird.',
    allowed: 'Erlaubt',
    allow: 'Erlauben',
    permissionHint: 'Wenn das System nicht gefragt hat, schalten Sie DuoWave in den geöffneten „Systemeinstellungen“ ein. Die Bildschirmaufnahme funktioniert vielleicht erst nach einem Neustart von DuoWave.',

    // Shared with DuoWave
    sharedSection: 'Geteilt mit DuoWave',
    thinkingTitle: 'Denken für den Bildschirm',
    thinkingNone: 'Kein Modell gewählt: Wählen Sie eines unter „Modell“.',
    online: 'über das Internet',
    noPictures: 'Dieses Modell sieht keine Bilder. Die Bildschirmsteuerung braucht ein Modell, das sie sieht.',
    hearingVoice: 'Hören und Stimme der Antworten',
    hearingVoiceSub: 'Dieselben wie unter „Stimme und Hören“.',
    open: 'Öffnen',

    // How to call it
    callSection: 'So rufen Sie es auf',
    keyTitle: 'Eigene Taste',
    keySub: 'Gedrückt halten und sprechen: Der Satz wird sofort zu einem Befehl für den Bildschirm.',
    keyChange: 'Ändern',
    keyTaken: 'Diese Taste hält ein anderes Programm: Wählen Sie eine andere.',
    keyUnreadable: 'Das ist keine Taste: Wählen Sie eine andere.',
    voiceTitle: 'Per Stimme',
    voiceSub: 'Beginnen Sie mit „Am Computer“: „Am Computer, öffne Notizen“. Oder tippen Sie auf „Per Stimme steuern“: Jeder Satz wird zu einem Befehl, bis Sie „genug“ sagen.',
    listen: 'Per Stimme steuern',
    listeningTitle: 'Wartet auf Befehle',
    listeningSub: 'Jeder Satz ist ein Befehl für den Bildschirm. Sagen Sie „genug“ oder tippen Sie auf die Taste, um zu beenden.',
    listenStop: 'Genug',
    listenOnTitle: 'Nach einem Befehl weiter zuhören',
    listenOnSub: 'Nach einem Sprachbefehl bleibt das Mikrofon an. Während der Bildschirm arbeitet, können Sie ihn korrigieren, „was machst du?“ fragen oder „dann …“ sagen. Sagen Sie „genug“, um aufzuhören.',
    aloudTitle: 'Laut antworten',
    aloudSub: 'Der Bildschirm spricht seine Antworten laut. Ausgeschaltet erscheinen sie auf der Insel, und eine Mitteilung sagt Ihnen, wann die Arbeit fertig ist.',
    commandTitle: 'Oder schreiben',
    commandPlaceholder: 'Zum Beispiel: öffne Notizen und lege eine Notiz „Brot kaufen“ an',
    commandGo: 'Machen',
    commandTry: 'Ohne Klicken ausprobieren',
    commandTryHint: 'Ein Schritt auf dem echten Bildschirm: Was das Modell drücken würde, wird darauf markiert, nichts wird gedrückt',

    // Safety
    safetySection: 'Sicherheit',
    mayTitle: 'Was auf dem Bildschirm erlaubt ist',
    maySub: 'Senden, kaufen oder löschen: nur mit Ihrem Ja.',
    whoTitle: 'Wer es per Stimme rufen darf',
    whoValue: 'Nur Sie',
    whoStations: 'Sie und die Lautsprecher des Zuhauses',
    whoSub: 'Von diesem Mac: mit der eigenen Taste, der Schaltfläche und den Worten „Am Computer …“. Nicht von Lautsprechern.',
    whoStationsSub: 'Von diesem Mac und den Lautsprechern des Zuhauses: „Alice, am Computer …“.',
    whoStationsWarn: 'Stimmen werden noch nicht unterschieden: Jeder neben einem Lautsprecher könnte dem Bildschirm einen Befehl geben.',
    phonesTitle: 'Telefone',
    phonesSub: "Sprachbefehle an den Bildschirm von den Telefonen des Zuhauses, zu Hause und unterwegs. Senden, kaufen oder löschen nur auf diesem Mac.",

    // A work acts
    actingTitle: 'DuoWave steuert den Bildschirm',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} erledigt` : line),
    actingStarted: 'Beginnt',
    stop: 'Stopp',
    escapeHint: 'Escape oder Ihre eigene Maus stoppen es ebenfalls.',

    // The rights sheet
    rightAct: 'Klicken und tippen',
    rightActSub: 'In den Apps, für die unten keine eigene Regel steht.',
    rightOpen: 'Apps öffnen',
    rightDangerous: 'Senden, kaufen, löschen',
    rightDangerousSub: 'Nur mit Ihrem „Ja“ im DuoWave-Fenster: nie per Stimme, nie in der Pille.',
    rightOnline: 'Den Bildschirm einem Modell über das Internet zeigen',
    rightOnlineSub: 'Wenn das Denken nicht auf diesem Mac läuft, gehen die Bildschirmfotos dorthin.',
    passwords: 'Passwörter und Kartendaten',
    passwordsSub: 'Die gibt nur Sie ein.',
    never: 'Nie',
    appsTitle: 'Apps',
    appsNone: 'Eine Regel erscheint hier, nachdem Sie auf die Frage „In … klicken und tippen?“ mit „Immer“ geantwortet haben. Die Frage kommt, wenn „Klicken und tippen“ auf „Fragen“ steht.',
    appRemove: 'Entfernen',
    neverApps: 'DuoWave, Schlüsselbundverwaltung und Passwörter: nie, was auch immer das Blatt sagt.',
    limitsTitle: 'Grenzen',
    steps: 'Schritte pro Befehl',
    minutes: 'Minuten pro Befehl',

    // The key
    keyWindow: 'Die Taste der Bildschirmsteuerung',
    keyRecord: 'Aufnehmen',
    keyPress: 'Drücken Sie die Kombination',
    keyCancel: 'Abbrechen',
    keyNeedsModifier: 'Es braucht eine Kombination mit ⌃, ⌥ oder ⌘.',
    keyUnknown: 'Diese Taste kann nicht genommen werden.',
    keyDefault: (label: string) => `Wie vorher: ${label}`,
    keyHint: 'Halten Sie sie, während Sie sprechen. Losgelassen – DuoWave beginnt.',

    // The switch
    onTitle: 'Bildschirmsteuerung auf diesem Mac',
    onSub: 'DuoWave klickt und tippt auf Ihren Befehl auf dem Bildschirm. Das Modell Dexter-1 läuft auf diesem Mac.',
    experimental: 'Experimentelle Funktion',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Schritte des Befehls',
    notesTitle: 'Hinweise zu Apps',
    notesSub: 'Hinweise, die DuoWave liest, während es in einer App arbeitet.',
    notesHint: 'Jede Zeile ist ein Hinweis, bis zu fünf pro App. Hinweise ersetzen nie die Fragen aus „Was auf dem Bildschirm erlaubt ist“.',
    notesNoApps: 'Apps erscheinen hier, sobald DuoWave in ihnen gearbeitet hat und Sie „Immer“ geantwortet haben.',
    notesPlaceholder: 'Zum Beispiel: nur in privaten Chats antworten',
    notesSave: 'Sichern',
    notesCancel: 'Abbrechen',
    notesDelete: 'Hinweise löschen',
    notesWith: 'Mit Hinweisen',
    notesAdd: 'App hinzufügen',
    notesPick: 'App wählen',
    // The layer over the screen: the question in place
};

export default de;

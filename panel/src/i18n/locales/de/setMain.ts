// German: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const de: PartialTranslation<typeof ru> = {
    attention: 'Ein Blick lohnt sich',
    hearing: 'Hören',
    whereHere: 'hier',
    whereHelper: 'Helfer',
    whereCloud: 'Cloud',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Stimme',
    and: 'und',
    // The state on the right
    works: 'läuft',
    broken: 'funktioniert nicht',
    notChosen: 'nicht gewählt',
    limit: 'Limit',
    look: 'braucht einen Blick',
    preparing: (percent: number | null) => (percent === null ? 'wird vorbereitet' : `wird vorbereitet, ${percent}%`),
    off: 'aus',
    starting: 'startet',
    downloading: (percent: number | null) => (percent === null ? 'wird geladen' : `wird geladen, ${percent}%`),
    stopping: 'hält an',
    failed: 'Fehler',
    paused: 'wartet auf „Erneut“',
    notHere: 'nicht auf diesem Computer',
    // Hearing
    hearHere: 'Erkennt Sprache auf diesem Computer',
    hearHereStation: 'Der Lautsprecher erkennt Sprache selbst',
    hearBy: (name: string) => `„${name}“ erkennt Sprache`,
    hearCloud: (name: string) => (name ? `Sprache wird in der Cloud erkannt, ${name}` : 'Sprache wird in der Cloud erkannt'),
    hearYandex: 'Die Cloud des Lautsprechers erkennt Sprache',
    hearNone: 'Gerade erkennt niemand Sprache',
    // Model
    whereHearing: 'Wo Sprache erkannt wird',
    whereVoice: 'Wo die Stimme erklingt',
    whereModel: 'Wo das Modell denkt',
    whereAbout: 'Das gewählte Gerät läuft, solange es verbunden ist. Ist es das nicht, nimmt das Zuhause das nächste der Reihe nach.',
    whereHome: 'Wie das Zuhause entscheidet',
    whereHomeSub: 'Nach der Reihenfolge der Turbos in „Geräte“',
    whereNow: 'Läuft gerade',
    whereAway: 'Nicht verbunden',
    modelAuto: (provider: string) => `${provider}, DuoWave wählt das schnelle und das schlaue Modell selbst`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, schnell ${fast}, schlau ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Schnell in ${fastProvider}, schlau in ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Aus den Starteinstellungen: ${title}, ${model}`,
    modelNone: 'Noch kein Modell gewählt',
    // Voice
    speakHere: 'Antwortet laut auf diesem Computer',
    speakHereStation: 'Der Lautsprecher antwortet selbst laut',
    speakBy: (name: string) => `„${name}“ antwortet laut`,
    speakCloud: (name: string) => (name ? `Die Stimme kommt aus der Cloud, ${name}` : 'Die Stimme kommt aus der Cloud'),
    speakAlice: 'Antwortet mit der Stimme des Lautsprechers',
    speakNone: 'Gerade antwortet niemand laut',
    // Agent
    agentBox: 'In einer eigenen Linux-Maschine auf diesem Computer',
    agentElsewhere: 'Für diesen Computer gibt es noch keinen eingebauten Agenten. Einen eigenen Agenten können Sie auf der Seite „Agent“ verbinden.',
    // Connections
    connectedNone: 'Noch nichts verbunden',
    connectedMore: (names: string, more: number) => `${names} und ${more} weitere`,
    connectedCount: (n: number) => `${n} verbunden`,
    connectedZero: 'keine',
    // Devices
    count: (n: number) => (['eins', 'zwei', 'drei', 'vier'][n - 1] ?? String(n)),
    hears: 'hört',
    thinks: 'denkt',
    speaks: 'spricht',
    thisComputer: 'Dieser Computer',
    offline: (n: number) => `offline: ${n}`,
    // This computer
    launchAtLogin: 'Beim Anmelden starten',
    launchAtLoginSub: 'DuoWave startet mit dem Computer und läuft im Hintergrund.',
    keepAwake: 'Computer wach halten',
    keepAwakeSub: 'Der Agent fertigt Aufgaben, während Sie weg sind. Der Bildschirm darf dunkel werden.',
};

export default de;

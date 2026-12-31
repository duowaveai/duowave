// German: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

import { plural } from '../../format';

const WILL: Record<number, string> = { 2: 'Zwei Geräte bekommen das Update', 3: 'Drei Geräte bekommen das Update', 4: 'Vier Geräte bekommen das Update' };

export default {
    lead: 'Welche Version auf jedem Gerät installiert ist.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Version ${version} ist da`,
    urgent: (version: string) => `Dringendes Update ${version}`,
    will: (names: string, several: boolean) => (several ? `Das Update bekommen: ${names}` : `Das Update bekommt: ${names}`),
    willCount: (n: number) => WILL[n] ?? plural(n, { one: 'Ein Gerät bekommt das Update', other: `${n} Geräte bekommen das Update` }),
    now: (version: string) => `Installiert ist ${version}`,
    whatsNew: 'Was ist neu',
    whatsNewIn: (version: string) => `Neu in Version ${version}`,
    whatsNewHere: 'Neu in dieser Version',
    all: 'Alle aktualisieren',
    one: 'Aktualisieren',
    onlyOwner: 'Nur der Besitzer kann aktualisieren.',
    urgentAuto: 'Es behebt etwas Wichtiges. DuoWave installiert es innerhalb einer Stunde von selbst, Sie können es auch jetzt tun.',
    urgentManual: 'Es behebt etwas Wichtiges. Installieren Sie es so bald wie möglich.',

    // An update goes
    goes: (version: string) => `${version} wird installiert`,
    doneOf: (done: number, total: number) => `${done} von ${total}`,
    left: { mac: 'Nur der Mac fehlt noch', computer: 'Nur der Computer fehlt noch', speaker: 'Nur der Lautsprecher fehlt noch' },
    inTurn: 'Die Geräte werden nacheinander aktualisiert',

    // Everything is fresh
    fresh: 'Alles ist aktuell',
    version: (version: string) => `Version ${version}`,
    newest: (checked: string) => `Es gibt nichts Neueres. ${checked}`,
    checkedToday: (time: string) => `Heute um ${time} geprüft`,
    checkedYesterday: (time: string) => `Gestern um ${time} geprüft`,
    checkedOn: (day: string, time: string) => `Am ${day} um ${time} geprüft`,
    checking: 'Suche nach einer neuen Version',
    check: 'Prüfen',
    notRead: 'Die Suche nach neuen Versionen hat nicht geklappt',
    notReadYet: 'Nach neuen Versionen wurde noch nicht gesucht',
    noFeed: 'Hier wird nicht nach neuen Versionen gesucht',
    noFeedSub: 'Es ist nicht angegeben, woher sie kommen.',

    // The computer sleeps
    asleep: (name: string) => `${name} schläft`,
    speakerWaits: 'Der Lautsprecher wartet mit dem Update auf ihn.',
    later: 'Das Update beginnt von selbst, sobald er aufwacht.',
    itself: 'Er wird aktualisiert, sobald er aufwacht.',
    wake: { mac: 'Mac aufwecken', computer: 'Computer aufwecken' },
    waking: 'Wecke auf…',
    notWoke: { mac: 'Der Mac ist nicht aufgewacht. Das Update beginnt von selbst, sobald er online ist.', computer: 'Der Computer ist nicht aufgewacht. Das Update beginnt von selbst, sobald er online ist.' },
    whenAwake: 'Nach dem Aufwachen aktualisieren',
    callOff: 'Abbrechen',

    // It did not go in
    failed: 'Die neue Version wurde nicht installiert',
    retry: 'Erneut versuchen',

    // Only by hand
    byHand: 'Von hier aus lässt sie sich nicht installieren. Was zu tun ist, steht beim Gerät.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Geräte der Reihe nach',
    devices: 'Geräte',
    fromTo: (from: string, to: string) => `Von ${from} auf ${to}`,
    only: { itself: 'Lädt die neue Version selbst herunter', mac: 'Holt die neue Version vom Mac', computer: 'Holt die neue Version vom Computer' },
    first: { itself: 'Ist zuerst dran und lädt die neue Version herunter', speaker: 'Ist zuerst dran und lädt die neue Version herunter', mac: 'Ist zuerst dran und holt die neue Version vom Mac', computer: 'Ist zuerst dran und holt die neue Version vom Computer' },
    next: { itself: 'Ist danach dran und lädt die neue Version herunter', mac: 'Ist danach dran und holt die neue Version vom Mac', computer: 'Ist danach dran und holt die neue Version vom Computer' },
    short: { first: 'Zuerst', firstSpeaker: 'Zuerst', next: 'Danach' },
    waits: 'Kommt noch an die Reihe',
    waitsFor: { mac: 'Wartet auf den Mac', computer: 'Wartet auf den Computer' },
    downloads: 'Lädt gerade die neue Version herunter',
    sends: { mac: 'Der Mac schickt ihm die neue Version', computer: 'Der Computer schickt ihm die neue Version' },
    installs: 'Installiert die neue Version',
    restarts: 'Startet neu',
    tries: 'Probiert die neue Version aus',
    done: 'Fertig',
    sleeps: 'Schläft',
    sleepsLater: 'Schläft, wird nach dem Aufwachen aktualisiert',
    unknown: 'Offline',

    // Under the list
    willRestart: 'Während des Updates startet DuoWave neu.',
    willRestartEach: 'Während des Updates startet DuoWave auf jedem Gerät neu.',
    keepOn: { mac: 'Schalten Sie den Mac nicht aus, solange das Update läuft.', computer: 'Schalten Sie den Computer nicht aus, solange das Update läuft.' },
    goesBack: (version: string) => `Startet die neue Version auf dem Lautsprecher nicht, kehrt er von selbst zu ${version} zurück.`,
    whyFirst: { mac: 'Der Lautsprecher bekommt die neue Version vom Mac, deshalb ist der Mac zuerst dran.', computer: 'Der Lautsprecher bekommt die neue Version vom Computer, deshalb ist der Computer zuerst dran.' },
    phoneApp: (store: string) => `Die App auf dem Telefon aktualisieren Sie hier: ${store}.`,
    trialTrying: (version: string, until: string) => `Der Lautsprecher probiert die Version ${version} bis ${until} aus. Startet sie nicht, kehrt er von selbst zur vorherigen zurück.`,
    trialWaiting: 'Die neue Version hat den Test bestanden. DuoWave startet neu, sobald der Lautsprecher still ist. Das dauert ein paar Sekunden.',
    trialStuck: (version: string, why: string) => `Version ${version} läuft, wurde aber nicht auf dem Lautsprecher gespeichert. ${why}`,
    trialAppsPaused: 'Die Apps des Lautsprechers sind während des Tests aus und schalten sich danach von selbst wieder ein.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'jetzt prüfen', auto: 'Lautsprecher automatisch aktualisieren', alone: { mac: 'ohne den Mac aktualisieren', computer: 'ohne den Computer aktualisieren' }, notes: 'Neues in dieser Version' },
    checkNow: 'Jetzt prüfen',
    auto: 'Lautsprecher automatisch aktualisieren',
    autoSub: { mac: 'Sobald der Mac aktualisiert ist, gibt er die neue Version von selbst an den Lautsprecher weiter', computer: 'Sobald der Computer aktualisiert ist, gibt er die neue Version von selbst an den Lautsprecher weiter' },
    alone: { mac: 'Lautsprecher ohne den Mac aktualisieren', computer: 'Lautsprecher ohne den Computer aktualisieren' },
    aloneSub: 'Er lädt die neue Version selbst herunter',
    aloneTitle: { mac: 'Lautsprecher ohne den Mac aktualisieren?', computer: 'Lautsprecher ohne den Computer aktualisieren?' },
    aloneText: {
        mac: 'Normalerweise bekommt der Lautsprecher die neue Version vom Mac. Ohne den Mac lädt der Lautsprecher sie selbst herunter, prüft die Signatur und probiert sie aus. Startet die neue Version nicht, kehrt der Lautsprecher zur vorherigen zurück. Sobald der Mac online ist, aktualisieren Sie DuoWave auch dort.',
        computer: 'Normalerweise bekommt der Lautsprecher die neue Version vom Computer. Ohne den Computer lädt der Lautsprecher sie selbst herunter, prüft die Signatur und probiert sie aus. Startet die neue Version nicht, kehrt der Lautsprecher zur vorherigen zurück. Sobald der Computer online ist, aktualisieren Sie DuoWave auch dort.',
    },

    // The strip over a place
    strip: 'Neue Version von DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Details',
    hide: 'Bis zur nächsten Version ausblenden',
};

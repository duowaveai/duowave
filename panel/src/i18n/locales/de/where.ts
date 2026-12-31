// German: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Gilt sofort auf allen Geräten',
    asleep: { mac: 'Gilt, sobald der Mac aufwacht', computer: 'Gilt, sobald der Computer aufwacht' },
    screens: 'Gilt auf allen Ihren Bildschirmen',
    each: 'Gilt für jedes Gerät einzeln',
    own: {
        mac: 'Gilt nur auf diesem Mac',
        computer: 'Gilt nur auf diesem Computer',
        speaker: 'Gilt nur auf diesem Lautsprecher',
        phone: 'Gilt nur auf diesem Telefon',
        browser: 'Gilt nur in diesem Browser',
    },
    far: {
        mac: 'Nur auf dem Mac selbst änderbar',
        computer: 'Nur auf dem Computer selbst änderbar',
        phone: 'Nur auf dem Telefon selbst änderbar',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Was sich ändert',
    when: 'Wann',
    who: 'Wer es ändern kann',
    kept: 'Wo es gespeichert ist',
    whatOnly: (name: string) => `Nur ${name}`,
    whatBrowser: 'Nur dieser Browser',
    whatScreens: 'Alle Ihre Bildschirme. Andere Personen zu Hause haben ihre eigenen',
    whatEach: 'Das Gerät, dessen Seite Sie öffnen',
    whenOnce: 'Sofort',
    whenAwake: 'Sofort. Ein schlafendes Gerät übernimmt es, sobald es aufwacht',
    whenWakes: { mac: 'Sobald der Mac aufwacht. Bis dahin merkt sich der Hub Ihre Wahl', computer: 'Sobald der Computer aufwacht. Bis dahin merkt sich der Hub Ihre Wahl' },
    whoOwner: 'Der Besitzer, von jedem Gerät aus',
    whoYou: 'Sie, von jedem Gerät aus',
    whoHere: {
        mac: 'Sie, auf dem Mac selbst',
        computer: 'Sie, auf dem Computer selbst',
        phone: 'Sie, auf dem Telefon selbst',
        browser: 'Sie, im Browser selbst',
    },
    whoEach: 'Sie bei Ihrem Computer und Telefon, der Besitzer bei einem Lautsprecher',
    keptHub: 'Auf dem Hub',
    keptHubOn: (name: string) => `Auf dem Hub, derzeit: ${name}`,
    keptHere: {
        mac: 'Auf diesem Mac',
        computer: 'Auf diesem Computer',
        phone: 'Auf diesem Telefon',
        browser: 'In diesem Browser',
    },
    keptFar: {
        mac: 'Auf dem Mac selbst',
        computer: 'Auf dem Computer selbst',
        phone: 'Auf dem Telefon selbst',
    },
    keptEach: 'Auf dem Gerät selbst, bei einem Lautsprecher auf dem Hub',

    // The list of the settings
    groupAll: 'Für alle Geräte gemeinsam',
    groupDevices: 'Geräte',
    add: 'Hinzufügen',
    // The search: an app that keeps settings of its own
    apps: 'Apps',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'Hub',
    lines: {
        here: {
            mac: 'Dieser Mac',
            computer: 'Dieser Computer',
            speaker: 'Dieser Lautsprecher',
            phone: 'Dieses Telefon',
        },
        hereHub: { mac: 'Dieser Mac, Hub', computer: 'Dieser Computer, Hub' },
        hereHelps: { mac: 'Dieser Mac, hilft dem Hub', computer: 'Dieser Computer, hilft dem Hub' },
        farHub: 'Hub, bewahrt die Einstellungen',
        farHelps: 'Turbo, hilft dem Hub',
        farPhone: 'Chat, Stimme und Einstellungen',
        hears: 'Hört zu und antwortet',
        relay: 'Öffnet die Steuerzentrale aus jedem Netzwerk',
    },
    // The dot of a device that sleeps or does not answer
    away: 'offline',
    online: 'online',
};

export default words;

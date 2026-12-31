// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Vale para todos los dispositivos a la vez',
    asleep: { mac: 'Se aplicará cuando el Mac despierte', computer: 'Se aplicará cuando el equipo despierte' },
    screens: 'Vale para todas tus pantallas',
    each: 'Cada dispositivo tiene el suyo',
    own: {
        mac: 'Vale solo para este Mac',
        computer: 'Vale solo para este equipo',
        speaker: 'Vale solo para este altavoz',
        phone: 'Vale solo para este teléfono',
        browser: 'Vale solo para este navegador',
    },
    far: {
        mac: 'Solo se cambia en el propio Mac',
        computer: 'Solo se cambia en el propio equipo',
        phone: 'Solo se cambia en el propio teléfono',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Qué cambia',
    when: 'Cuándo',
    who: 'Quién puede cambiarlo',
    kept: 'Dónde se guarda',
    whatOnly: (name: string) => `Solo ${name}`,
    whatBrowser: 'Solo este navegador',
    whatScreens: 'Todas tus pantallas. Las demás personas del hogar tienen las suyas',
    whatEach: 'El dispositivo cuya página abras',
    whenOnce: 'Enseguida',
    whenAwake: 'Enseguida. Si un dispositivo está dormido, cuando despierte',
    whenWakes: { mac: 'Cuando el Mac despierte. Hasta entonces el hub recuerda tu elección', computer: 'Cuando el equipo despierte. Hasta entonces el hub recuerda tu elección' },
    whoOwner: 'El dueño, desde cualquier dispositivo',
    whoYou: 'Tú, desde cualquier dispositivo',
    whoHere: {
        mac: 'Tú, en el propio Mac',
        computer: 'Tú, en el propio equipo',
        phone: 'Tú, en el propio teléfono',
        browser: 'Tú, en ese mismo navegador',
    },
    whoEach: 'En tu equipo y tu teléfono, tú. En un altavoz, el dueño',
    keptHub: 'En el hub',
    keptHubOn: (name: string) => `En el hub, ahora: ${name}`,
    keptHere: {
        mac: 'En este Mac',
        computer: 'En este equipo',
        phone: 'En este teléfono',
        browser: 'En este navegador',
    },
    keptFar: {
        mac: 'En el propio Mac',
        computer: 'En el propio equipo',
        phone: 'En el propio teléfono',
    },
    keptEach: 'En el propio dispositivo. Si es un altavoz, en el hub',

    // The list of the settings
    groupAll: 'Para todos los dispositivos',
    groupDevices: 'Dispositivos',
    add: 'Añadir',
    // The search: an app that keeps settings of its own
    apps: 'Apps',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Este Mac',
            computer: 'Este equipo',
            speaker: 'Este altavoz',
            phone: 'Este teléfono',
        },
        hereHub: { mac: 'Este Mac, el hub', computer: 'Este equipo, el hub' },
        hereHelps: { mac: 'Este Mac, ayuda al hub', computer: 'Este equipo, ayuda al hub' },
        farHub: 'Hub, guarda los ajustes',
        farHelps: 'Turbo, ayuda al hub',
        farPhone: 'Chat, voz y ajustes',
        hears: 'Escucha y responde',
        relay: 'Abre el panel desde cualquier red',
    },
    // The dot of a device that sleeps or does not answer
    away: 'sin conexión',
    online: 'en línea',
};

export default words;

// French: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'S’applique à tous les appareils à la fois',
    asleep: { mac: 'S’appliquera au réveil du Mac', computer: 'S’appliquera au réveil de l’ordinateur' },
    screens: 'S’applique à tous vos écrans',
    each: 'S’applique à chaque appareil séparément',
    own: {
        mac: 'S’applique seulement à ce Mac',
        computer: 'S’applique seulement à cet ordinateur',
        speaker: 'S’applique seulement à cette enceinte',
        phone: 'S’applique seulement à ce téléphone',
        browser: 'S’applique seulement à ce navigateur',
    },
    far: {
        mac: 'Modifiable seulement sur le Mac lui-même',
        computer: 'Modifiable seulement sur l’ordinateur lui-même',
        phone: 'Modifiable seulement sur le téléphone lui-même',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Ce qui change',
    when: 'Quand',
    who: 'Qui peut le changer',
    kept: 'Où c’est gardé',
    whatOnly: (name: string) => `Seulement ${name}`,
    whatBrowser: 'Seulement ce navigateur',
    whatScreens: 'Tous vos écrans. Les autres personnes de la maison ont les leurs',
    whatEach: 'L’appareil dont vous ouvrez la page',
    whenOnce: 'Tout de suite',
    whenAwake: 'Tout de suite. Un appareil en veille le reçoit à son réveil',
    whenWakes: { mac: 'Au réveil du Mac. D’ici là, le hub garde votre choix', computer: 'Au réveil de l’ordinateur. D’ici là, le hub garde votre choix' },
    whoOwner: 'Le propriétaire, depuis n’importe quel appareil',
    whoYou: 'Vous, depuis n’importe quel appareil',
    whoHere: {
        mac: 'Vous, sur le Mac lui-même',
        computer: 'Vous, sur l’ordinateur lui-même',
        phone: 'Vous, sur le téléphone lui-même',
        browser: 'Vous, dans le navigateur lui-même',
    },
    whoEach: 'Vous pour votre ordinateur et votre téléphone, le propriétaire pour une enceinte',
    keptHub: 'Sur le hub',
    keptHubOn: (name: string) => `Sur le hub, en ce moment : ${name}`,
    keptHere: {
        mac: 'Sur ce Mac',
        computer: 'Sur cet ordinateur',
        phone: 'Sur ce téléphone',
        browser: 'Dans ce navigateur',
    },
    keptFar: {
        mac: 'Sur le Mac lui-même',
        computer: 'Sur l’ordinateur lui-même',
        phone: 'Sur le téléphone lui-même',
    },
    keptEach: 'Sur l’appareil lui-même, et sur le hub pour une enceinte',

    // The list of the settings
    groupAll: 'Communs à tous les appareils',
    groupDevices: 'Appareils',
    add: 'Ajouter',
    // The search: an app that keeps settings of its own
    apps: 'Applications',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Ce Mac',
            computer: 'Cet ordinateur',
            speaker: 'Cette enceinte',
            phone: 'Ce téléphone',
        },
        hereHub: { mac: 'Ce Mac, hub', computer: 'Cet ordinateur, hub' },
        hereHelps: { mac: 'Ce Mac, aide le hub', computer: 'Cet ordinateur, aide le hub' },
        farHub: 'Hub, garde les réglages',
        farHelps: 'Turbo, aide le hub',
        farPhone: 'Chat, voix et réglages',
        hears: 'Écoute et répond',
        relay: 'Ouvre le tableau de bord depuis n’importe quel réseau',
    },
    // The dot of a device that sleeps or does not answer
    away: 'hors ligne',
    online: 'en ligne',
};

export default words;

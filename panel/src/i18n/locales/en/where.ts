// Whose setting this is (docs/plans/hub-and-devices.md, «Words»): the label beside a heading, the four lines of its card,
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { Translation } from '../../types';
import type ru from '../ru/where';

const en: Translation<typeof ru> = {
    // The label
    all: 'Applies to all devices at once',
    asleep: { mac: 'Takes effect when the Mac wakes up', computer: 'Takes effect when the computer wakes up' },
    screens: 'Applies to all your screens',
    each: 'Each device has its own',
    own: {
        mac: 'Applies only to this Mac',
        computer: 'Applies only to this computer',
        speaker: 'Applies only to this speaker',
        phone: 'Applies only to this phone',
        browser: 'Applies only to this browser',
    },
    far: {
        mac: 'Can be changed only on the Mac itself',
        computer: 'Can be changed only on the computer itself',
        phone: 'Can be changed only on the phone itself',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'What changes',
    when: 'When',
    who: 'Who can change it',
    kept: 'Where it is kept',
    whatOnly: (name: string) => `Only ${name}`,
    whatBrowser: 'Only this browser',
    whatScreens: 'All your screens. Other people at home have their own',
    whatEach: 'The device whose page you open',
    whenOnce: 'At once',
    whenAwake: 'At once. A device that sleeps gets it when it wakes up',
    whenWakes: { mac: 'When the Mac wakes up. Until then the hub keeps your choice', computer: 'When the computer wakes up. Until then the hub keeps your choice' },
    whoOwner: 'The owner, from any device',
    whoYou: 'You, from any device',
    whoHere: {
        mac: 'You, on the Mac itself',
        computer: 'You, on the computer itself',
        phone: 'You, on the phone itself',
        browser: 'You, in that browser',
    },
    whoEach: 'You for your computer and phone, the owner for a speaker',
    keptHub: 'On the hub',
    keptHubOn: (name: string) => `On the hub, now it is ${name}`,
    keptHere: {
        mac: 'On this Mac',
        computer: 'On this computer',
        phone: 'On this phone',
        browser: 'In this browser',
    },
    keptFar: {
        mac: 'On the Mac itself',
        computer: 'On the computer itself',
        phone: 'On the phone itself',
    },
    keptEach: 'On the device itself, for a speaker on the hub',

    // The list of the settings
    groupAll: 'Shared by all devices',
    groupDevices: 'Devices',
    add: 'Add',
    // The search: an app that keeps settings of its own
    apps: 'Apps',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'This Mac',
            computer: 'This computer',
            speaker: 'This speaker',
            phone: 'This phone',
        },
        hereHub: { mac: 'This Mac, the hub', computer: 'This computer, the hub' },
        hereHelps: { mac: 'This Mac, helps the hub', computer: 'This computer, helps the hub' },
        farHub: 'Hub, keeps the settings',
        farHelps: 'Turbo, helps the hub',
        farPhone: 'Chat, voice and settings',
        hears: 'Listens and answers',
        relay: 'Opens the panel from any network',
    },
    // The dot of a device that sleeps or does not answer
    away: 'offline',
    online: 'online',
};

export default en;

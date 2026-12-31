// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Para sa lahat ng device nang sabay-sabay',
    asleep: { mac: 'Magkakabisa paggising ng Mac', computer: 'Magkakabisa paggising ng computer' },
    screens: 'Para sa lahat ng screen mo',
    each: 'May sarili ang bawat device',
    own: {
        mac: 'Para sa Mac na ito lang',
        computer: 'Para sa computer na ito lang',
        speaker: 'Para sa speaker na ito lang',
        phone: 'Para sa phone na ito lang',
        browser: 'Para sa browser na ito lang',
    },
    far: {
        mac: 'Sa Mac mismo lang mapapalitan',
        computer: 'Sa computer mismo lang mapapalitan',
        phone: 'Sa phone mismo lang mapapalitan',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Ano ang magbabago',
    when: 'Kailan',
    who: 'Sino ang makakapagpalit',
    kept: 'Saan naka-save',
    whatOnly: (name: string) => `Ang ${name} lang`,
    whatBrowser: 'Ang browser na ito lang',
    whatScreens: 'Lahat ng screen mo. May sarili ang ibang tao sa bahay',
    whatEach: 'Ang device na binuksan mo ang page',
    whenOnce: 'Agad',
    whenAwake: 'Agad. Kung natutulog ang device, paggising nito',
    whenWakes: { mac: 'Paggising ng Mac. Hanggang doon, tatandaan ng hub ang pinili mo', computer: 'Paggising ng computer. Hanggang doon, tatandaan ng hub ang pinili mo' },
    whoOwner: 'Ang may-ari, mula sa anumang device',
    whoYou: 'Ikaw, mula sa anumang device',
    whoHere: {
        mac: 'Ikaw, sa Mac mismo',
        computer: 'Ikaw, sa computer mismo',
        phone: 'Ikaw, sa phone mismo',
        browser: 'Ikaw, sa browser mismo',
    },
    whoEach: 'Ikaw para sa computer at phone mo, ang may-ari para sa speaker',
    keptHub: 'Sa hub',
    keptHubOn: (name: string) => `Sa hub, na ngayon ay ang ${name}`,
    keptHere: {
        mac: 'Sa Mac na ito',
        computer: 'Sa computer na ito',
        phone: 'Sa phone na ito',
        browser: 'Sa browser na ito',
    },
    keptFar: {
        mac: 'Sa Mac mismo',
        computer: 'Sa computer mismo',
        phone: 'Sa phone mismo',
    },
    keptEach: 'Sa device mismo, pero sa hub para sa speaker',

    // The list of the settings
    groupAll: 'Para sa lahat ng device',
    groupDevices: 'Mga Device',
    add: 'Magdagdag',
    // The search: an app that keeps settings of its own
    apps: 'Mga App',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Ang Mac na ito',
            computer: 'Ang computer na ito',
            speaker: 'Ang speaker na ito',
            phone: 'Ang phone na ito',
        },
        hereHub: { mac: 'Ang Mac na ito, ang hub', computer: 'Ang computer na ito, ang hub' },
        hereHelps: { mac: 'Ang Mac na ito, tumutulong sa hub', computer: 'Ang computer na ito, tumutulong sa hub' },
        farHub: 'Hub, itinatago ang mga setting',
        farHelps: 'Turbo, tumutulong sa hub',
        farPhone: 'Chat, boses at mga setting',
        hears: 'Nakikinig at sumasagot',
        relay: 'Binubuksan ang panel mula sa anumang network',
    },
    // The dot of a device that sleeps or does not answer
    away: 'offline',
    online: 'online',
};

export default words;

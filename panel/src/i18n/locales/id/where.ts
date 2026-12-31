// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Berlaku di semua perangkat sekaligus',
    asleep: { mac: 'Mulai berlaku saat Mac bangun', computer: 'Mulai berlaku saat komputer bangun' },
    screens: 'Berlaku di semua layar Anda',
    each: 'Setiap perangkat punya sendiri',
    own: {
        mac: 'Hanya berlaku di Mac ini',
        computer: 'Hanya berlaku di komputer ini',
        speaker: 'Hanya berlaku di speaker ini',
        phone: 'Hanya berlaku di ponsel ini',
        browser: 'Hanya berlaku di browser ini',
    },
    far: {
        mac: 'Hanya bisa diubah di Mac itu sendiri',
        computer: 'Hanya bisa diubah di komputer itu sendiri',
        phone: 'Hanya bisa diubah di ponsel itu sendiri',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Apa yang berubah',
    when: 'Kapan',
    who: 'Siapa yang bisa mengubahnya',
    kept: 'Di mana disimpan',
    whatOnly: (name: string) => `Hanya ${name}`,
    whatBrowser: 'Hanya browser ini',
    whatScreens: 'Semua layar Anda. Orang lain di rumah punya sendiri',
    whatEach: 'Perangkat yang halamannya Anda buka',
    whenOnce: 'Langsung',
    whenAwake: 'Langsung. Jika perangkat sedang tidur, setelah perangkat itu bangun',
    whenWakes: { mac: 'Saat Mac bangun. Sampai saat itu hub menyimpan pilihan Anda', computer: 'Saat komputer bangun. Sampai saat itu hub menyimpan pilihan Anda' },
    whoOwner: 'Pemilik, dari perangkat mana pun',
    whoYou: 'Anda, dari perangkat mana pun',
    whoHere: {
        mac: 'Anda, di Mac itu sendiri',
        computer: 'Anda, di komputer itu sendiri',
        phone: 'Anda, di ponsel itu sendiri',
        browser: 'Anda, di browser itu sendiri',
    },
    whoEach: 'Anda untuk komputer dan ponsel Anda, pemilik untuk speaker',
    keptHub: 'Di hub',
    keptHubOn: (name: string) => `Di hub, saat ini ${name}`,
    keptHere: {
        mac: 'Di Mac ini',
        computer: 'Di komputer ini',
        phone: 'Di ponsel ini',
        browser: 'Di browser ini',
    },
    keptFar: {
        mac: 'Di Mac itu sendiri',
        computer: 'Di komputer itu sendiri',
        phone: 'Di ponsel itu sendiri',
    },
    keptEach: 'Di perangkat itu sendiri. Untuk speaker, di hub',

    // The list of the settings
    groupAll: 'Untuk semua perangkat',
    groupDevices: 'Perangkat',
    add: 'Tambah',
    // The search: an app that keeps settings of its own
    apps: 'Aplikasi',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Mac ini',
            computer: 'Komputer ini',
            speaker: 'Speaker ini',
            phone: 'Ponsel ini',
        },
        hereHub: { mac: 'Mac ini, hub', computer: 'Komputer ini, hub' },
        hereHelps: { mac: 'Mac ini, membantu hub', computer: 'Komputer ini, membantu hub' },
        farHub: 'Hub, menyimpan pengaturan',
        farHelps: 'Turbo, membantu hub',
        farPhone: 'Chat, suara, dan pengaturan',
        hears: 'Mendengar dan menjawab',
        relay: 'Membuka panel dari jaringan mana pun',
    },
    // The dot of a device that sleeps or does not answer
    away: 'offline',
    online: 'online',
};

export default words;

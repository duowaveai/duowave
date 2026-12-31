// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Tüm cihazlarda aynı anda geçerli',
    asleep: { mac: 'Mac uyanınca geçerli olacak', computer: 'Bilgisayar uyanınca geçerli olacak' },
    screens: 'Tüm ekranlarınızda geçerli',
    each: 'Her cihazda ayrı geçerli',
    own: {
        mac: 'Yalnızca bu Mac’te geçerli',
        computer: 'Yalnızca bu bilgisayarda geçerli',
        speaker: 'Yalnızca bu hoparlörde geçerli',
        phone: 'Yalnızca bu telefonda geçerli',
        browser: 'Yalnızca bu tarayıcıda geçerli',
    },
    far: {
        mac: 'Yalnızca Mac’in kendisinde değiştirilebilir',
        computer: 'Yalnızca bilgisayarın kendisinde değiştirilebilir',
        phone: 'Yalnızca telefonun kendisinde değiştirilebilir',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'Ne değişir',
    when: 'Ne zaman',
    who: 'Kim değiştirebilir',
    kept: 'Nerede saklanır',
    whatOnly: (name: string) => `Yalnızca ${name}`,
    whatBrowser: 'Yalnızca bu tarayıcı',
    whatScreens: 'Tüm ekranlarınız. Evdeki diğer kişilerin kendi ayarı var',
    whatEach: 'Sayfasını açtığınız cihaz',
    whenOnce: 'Hemen',
    whenAwake: 'Hemen. Cihaz uyuyorsa uyandığında',
    whenWakes: { mac: 'Mac uyandığında. O zamana kadar hub seçiminizi hatırlar', computer: 'Bilgisayar uyandığında. O zamana kadar hub seçiminizi hatırlar' },
    whoOwner: 'Evin sahibi, herhangi bir cihazdan',
    whoYou: 'Siz, herhangi bir cihazdan',
    whoHere: {
        mac: 'Siz, Mac’in kendisinde',
        computer: 'Siz, bilgisayarın kendisinde',
        phone: 'Siz, telefonun kendisinde',
        browser: 'Siz, o tarayıcıda',
    },
    whoEach: 'Bilgisayarınız ve telefonunuz için siz, hoparlör için evin sahibi',
    keptHub: 'Hub’da',
    keptHubOn: (name: string) => `Hub’da, şu anki hub: ${name}`,
    keptHere: {
        mac: 'Bu Mac’te',
        computer: 'Bu bilgisayarda',
        phone: 'Bu telefonda',
        browser: 'Bu tarayıcıda',
    },
    keptFar: {
        mac: 'Mac’in kendisinde',
        computer: 'Bilgisayarın kendisinde',
        phone: 'Telefonun kendisinde',
    },
    keptEach: 'Cihazın kendisinde, hoparlör için hub’da',

    // The list of the settings
    groupAll: 'Tüm cihazlarda ortak',
    groupDevices: 'Cihazlar',
    add: 'Ekle',
    // The search: an app that keeps settings of its own
    apps: 'Uygulamalar',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Bu Mac',
            computer: 'Bu bilgisayar',
            speaker: 'Bu hoparlör',
            phone: 'Bu telefon',
        },
        hereHub: { mac: 'Bu Mac, hub', computer: 'Bu bilgisayar, hub' },
        hereHelps: { mac: 'Bu Mac, hub’a yardım eder', computer: 'Bu bilgisayar, hub’a yardım eder' },
        farHub: 'Hub, ayarları saklar',
        farHelps: 'Turbo, hub’a yardım eder',
        farPhone: 'Sohbet, ses ve ayarlar',
        hears: 'Dinler ve yanıt verir',
        relay: 'Paneli her ağdan açar',
    },
    // The dot of a device that sleeps or does not answer
    away: 'çevrimdışı',
    online: 'çevrimiçi',
};

export default words;

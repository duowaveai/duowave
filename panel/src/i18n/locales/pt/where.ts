// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/where.ts (a person who checked it writes «// checked» here).
// and the list of the settings with the home's devices. A sentence about a device known by its record is whole for each
// case: `mac`, `computer`, `speaker`, `phone`. The word goes by the device's own system and is never put into a sentence.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/where';

const words: PartialTranslation<typeof ru> = {
    // The label
    all: 'Vale para todos os dispositivos de uma vez',
    asleep: { mac: 'Vai valer quando o Mac acordar', computer: 'Vai valer quando o computador acordar' },
    screens: 'Vale para todas as suas telas',
    each: 'Cada dispositivo tem o seu',
    own: {
        mac: 'Vale só para este Mac',
        computer: 'Vale só para este computador',
        speaker: 'Vale só para este alto-falante',
        phone: 'Vale só para este celular',
        browser: 'Vale só para este navegador',
    },
    far: {
        mac: 'Só dá para mudar no próprio Mac',
        computer: 'Só dá para mudar no próprio computador',
        phone: 'Só dá para mudar no próprio celular',
    },

    // The label's card: what changes, when, who may change it, where it is kept
    what: 'O que muda',
    when: 'Quando',
    who: 'Quem pode mudar',
    kept: 'Onde fica guardado',
    whatOnly: (name: string) => `Só ${name}`,
    whatBrowser: 'Só este navegador',
    whatScreens: 'Todas as suas telas. As outras pessoas da casa têm as delas',
    whatEach: 'O dispositivo cuja página você abrir',
    whenOnce: 'Na hora',
    whenAwake: 'Na hora. Se um dispositivo estiver dormindo, quando ele acordar',
    whenWakes: { mac: 'Quando o Mac acordar. Até lá, o hub guarda a sua escolha', computer: 'Quando o computador acordar. Até lá, o hub guarda a sua escolha' },
    whoOwner: 'O dono, em qualquer dispositivo',
    whoYou: 'Você, em qualquer dispositivo',
    whoHere: {
        mac: 'Você, no próprio Mac',
        computer: 'Você, no próprio computador',
        phone: 'Você, no próprio celular',
        browser: 'Você, nesse mesmo navegador',
    },
    whoEach: 'No seu computador e no seu celular, você. Em um alto-falante, o dono',
    keptHub: 'No hub',
    keptHubOn: (name: string) => `No hub, agora: ${name}`,
    keptHere: {
        mac: 'Neste Mac',
        computer: 'Neste computador',
        phone: 'Neste celular',
        browser: 'Neste navegador',
    },
    keptFar: {
        mac: 'No próprio Mac',
        computer: 'No próprio computador',
        phone: 'No próprio celular',
    },
    keptEach: 'No próprio dispositivo. Se for um alto-falante, no hub',

    // The list of the settings
    groupAll: 'Para todos os dispositivos',
    groupDevices: 'Dispositivos',
    add: 'Adicionar',
    // The search: an app that keeps settings of its own
    apps: 'Apps',
    // Under a device's name. `hub` is the word these lines show in the theme's colour.
    hub: 'hub',
    lines: {
        here: {
            mac: 'Este Mac',
            computer: 'Este computador',
            speaker: 'Este alto-falante',
            phone: 'Este celular',
        },
        hereHub: { mac: 'Este Mac, o hub', computer: 'Este computador, o hub' },
        hereHelps: { mac: 'Este Mac, ajuda o hub', computer: 'Este computador, ajuda o hub' },
        farHub: 'Hub, guarda as configurações',
        farHelps: 'Turbo, ajuda o hub',
        farPhone: 'Chat, voz e configurações',
        hears: 'Escuta e responde',
        relay: 'Abre o painel de qualquer rede',
    },
    // The dot of a device that sleeps or does not answer
    away: 'offline',
    online: 'online',
};

export default words;

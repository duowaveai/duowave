// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

import { plural } from '../../format';

const WILL: Record<number, string> = { 2: 'Dois dispositivos vão ser atualizados', 3: 'Três dispositivos vão ser atualizados', 4: 'Quatro dispositivos vão ser atualizados' };

export default {
    lead: 'Qual versão cada dispositivo tem.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `A versão ${version} já está disponível`,
    urgent: (version: string) => `Atualização urgente ${version}`,
    will: (names: string, several: boolean) => (several ? `Vão ser atualizados: ${names}` : `Vai ser atualizado: ${names}`),
    willCount: (n: number) => WILL[n] ?? plural(n, { one: 'Um dispositivo vai ser atualizado', other: `${n} dispositivos vão ser atualizados` }),
    now: (version: string) => `Agora você tem a ${version}`,
    whatsNew: 'Novidades',
    whatsNewIn: (version: string) => `Novidades da versão ${version}`,
    whatsNewHere: 'Novidades desta versão',
    all: 'Atualizar tudo',
    one: 'Atualizar',
    onlyOwner: 'Só o dono pode atualizar.',
    urgentAuto: 'Corrige algo importante. O DuoWave vai instalar sozinho em até uma hora, ou você pode fazer isso agora.',
    urgentManual: 'Corrige algo importante. Instale o quanto antes.',

    // An update goes
    goes: (version: string) => `Instalando a versão ${version}`,
    doneOf: (done: number, total: number) => `${done} de ${total}`,
    left: { mac: 'Só falta o Mac', computer: 'Só falta o computador', speaker: 'Só falta o alto-falante' },
    inTurn: 'Os dispositivos são atualizados um depois do outro',

    // Everything is fresh
    fresh: 'Está tudo atualizado',
    version: (version: string) => `Versão ${version}`,
    newest: (checked: string) => `É a mais recente. ${checked}`,
    checkedToday: (time: string) => `Verificado hoje às ${time}`,
    checkedYesterday: (time: string) => `Verificado ontem às ${time}`,
    checkedOn: (day: string, time: string) => `Verificado em ${day} às ${time}`,
    checking: 'Verificando se há uma nova versão',
    check: 'Verificar',
    notRead: 'Não foi possível verificar se há novas versões',
    notReadYet: 'Ainda não foi verificado se há novas versões',
    noFeed: 'Novas versões não são verificadas aqui',
    noFeedSub: 'Não está indicado de onde baixá-las.',

    // The computer sleeps
    asleep: (name: string) => `${name} está dormindo`,
    speakerWaits: 'O alto-falante espera por ele para se atualizar.',
    later: 'Quando ele acordar, a atualização vai começar sozinha.',
    itself: 'Ele vai ser atualizado quando acordar.',
    wake: { mac: 'Acordar o Mac', computer: 'Acordar o computador' },
    waking: 'Acordando…',
    notWoke: { mac: 'O Mac não acordou. A atualização vai começar sozinha quando ele estiver online.', computer: 'O computador não acordou. A atualização vai começar sozinha quando ele estiver online.' },
    whenAwake: 'Atualizar quando acordar',
    callOff: 'Cancelar',

    // It did not go in
    failed: 'Não foi possível instalar a nova versão',
    retry: 'Tentar de novo',

    // Only by hand
    byHand: 'Não dá para instalar daqui. Ao lado do dispositivo está escrito o que fazer.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Dispositivos na ordem',
    devices: 'Dispositivos',
    fromTo: (from: string, to: string) => `Da ${from} para a ${to}`,
    only: { itself: 'Vai baixar a nova versão', mac: 'Vai receber do Mac a nova versão', computer: 'Vai receber do computador a nova versão' },
    first: { itself: 'Vem primeiro e vai baixar a nova versão', speaker: 'Vem primeiro e vai baixar a nova versão', mac: 'Vem primeiro e vai receber do Mac a nova versão', computer: 'Vem primeiro e vai receber do computador a nova versão' },
    next: { itself: 'Vem depois e vai baixar a nova versão', mac: 'Vem depois e vai receber do Mac a nova versão', computer: 'Vem depois e vai receber do computador a nova versão' },
    short: { first: 'Primeiro', firstSpeaker: 'Primeiro', next: 'Depois' },
    waits: 'Esperando a vez',
    waitsFor: { mac: 'Esperando o Mac', computer: 'Esperando o computador' },
    downloads: 'Baixando a nova versão',
    sends: { mac: 'O Mac está passando a nova versão para ele', computer: 'O computador está passando a nova versão para ele' },
    installs: 'Instalando a nova versão',
    restarts: 'Reiniciando',
    tries: 'Testando a nova versão',
    done: 'Pronto',
    sleeps: 'Dormindo',
    sleepsLater: 'Dormindo, vai ser atualizado quando acordar',
    unknown: 'Offline',

    // Under the list
    willRestart: 'O DuoWave vai reiniciar durante a atualização.',
    willRestartEach: 'O DuoWave vai reiniciar em cada dispositivo durante a atualização.',
    keepOn: { mac: 'Não desligue o Mac durante a atualização.', computer: 'Não desligue o computador durante a atualização.' },
    goesBack: (version: string) => `Se a nova versão não iniciar no alto-falante, ele volta sozinho para a ${version}.`,
    whyFirst: { mac: 'O Mac passa a nova versão para o alto-falante, por isso vem primeiro.', computer: 'O computador passa a nova versão para o alto-falante, por isso vem primeiro.' },
    phoneApp: (store: string) => `O app do celular é atualizado na loja ${store}.`,
    trialTrying: (version: string, until: string) =>
        `O alto-falante está testando a versão ${version} até as ${until}. Se ela não iniciar, ele volta sozinho para a versão anterior.`,
    trialWaiting: 'A nova versão passou no teste. O DuoWave vai reiniciar por alguns segundos quando o alto-falante ficar em silêncio.',
    trialStuck: (version: string, why: string) => `A versão ${version} funciona, mas não foi salva no alto-falante. ${why}`,
    trialAppsPaused: 'Durante o teste, os apps do alto-falante ficam desligados. Depois eles voltam a funcionar sozinhos.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'verificar agora', auto: 'atualizar o alto-falante automaticamente', alone: { mac: 'atualizá-lo sem o Mac', computer: 'atualizá-lo sem o computador' }, notes: 'novidades desta versão' },
    checkNow: 'Verificar agora',
    auto: 'Atualizar o alto-falante automaticamente',
    autoSub: { mac: 'Quando o Mac for atualizado, ele mesmo vai passar a nova versão para o alto-falante', computer: 'Quando o computador for atualizado, ele mesmo vai passar a nova versão para o alto-falante' },
    alone: { mac: 'Atualizar o alto-falante sem o Mac', computer: 'Atualizar o alto-falante sem o computador' },
    aloneSub: 'Ele mesmo vai baixar a nova versão',
    aloneTitle: { mac: 'Atualizar o alto-falante sem o Mac?', computer: 'Atualizar o alto-falante sem o computador?' },
    aloneText: {
        mac: 'Normalmente o Mac passa a nova versão para o alto-falante. Sem ele, o próprio alto-falante vai baixar a versão, conferir a assinatura e testar. Se a nova versão não iniciar, o alto-falante volta para a anterior. Quando o Mac estiver online, atualize o DuoWave nele também.',
        computer: 'Normalmente o computador passa a nova versão para o alto-falante. Sem ele, o próprio alto-falante vai baixar a versão, conferir a assinatura e testar. Se a nova versão não iniciar, o alto-falante volta para a anterior. Quando o computador estiver online, atualize o DuoWave nele também.',
    },

    // The strip over a place
    strip: 'Nova versão do DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Detalhes',
    hide: 'Ocultar até a próxima versão',
};

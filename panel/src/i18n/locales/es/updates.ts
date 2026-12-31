// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/updates.ts (a person who checked it writes «// checked» here).
// A phrase about a device is whole for each case: `mac`, `computer`, `speaker` (device-word.ts).

import { plural } from '../../format';

const WILL: Record<number, string> = { 2: 'Se actualizarán dos dispositivos', 3: 'Se actualizarán tres dispositivos', 4: 'Se actualizarán cuatro dispositivos' };

export default {
    lead: 'Qué versión tiene cada dispositivo.',

    // A new version is out. `names`: “Mac in the study and speaker “Kitchen””
    out: (version: string) => `Ya está disponible la versión ${version}`,
    urgent: (version: string) => `Actualización urgente ${version}`,
    will: (names: string, several: boolean) => (several ? `Se actualizarán: ${names}` : `Se actualizará: ${names}`),
    willCount: (n: number) => WILL[n] ?? plural(n, { one: 'Se actualizará un dispositivo', other: `Se actualizarán ${n} dispositivos` }),
    now: (version: string) => `Ahora tienes la ${version}`,
    whatsNew: 'Novedades',
    whatsNewIn: (version: string) => `Novedades de la versión ${version}`,
    whatsNewHere: 'Novedades de esta versión',
    all: 'Actualizar todo',
    one: 'Actualizar',
    onlyOwner: 'Solo el dueño puede actualizar.',
    urgentAuto: 'Corrige algo importante. DuoWave la instalará por su cuenta en menos de una hora, o puedes hacerlo tú ahora.',
    urgentManual: 'Corrige algo importante. Instálala lo antes posible.',

    // An update goes
    goes: (version: string) => `Instalando la versión ${version}`,
    doneOf: (done: number, total: number) => `${done} de ${total}`,
    left: { mac: 'Solo falta el Mac', computer: 'Solo falta el equipo', speaker: 'Solo falta el altavoz' },
    inTurn: 'Los dispositivos se actualizan uno tras otro',

    // Everything is fresh
    fresh: 'Todo está al día',
    version: (version: string) => `Versión ${version}`,
    newest: (checked: string) => `Es la más reciente. ${checked}`,
    checkedToday: (time: string) => `Comprobado hoy a las ${time}`,
    checkedYesterday: (time: string) => `Comprobado ayer a las ${time}`,
    checkedOn: (day: string, time: string) => `Comprobado el ${day} a las ${time}`,
    checking: 'Comprobando si hay una versión nueva',
    check: 'Comprobar',
    notRead: 'No se pudo comprobar si hay versiones nuevas',
    notReadYet: 'Aún no se ha comprobado si hay versiones nuevas',
    noFeed: 'Aquí no se comprueba si hay versiones nuevas',
    noFeedSub: 'No está indicado de dónde descargarlas.',

    // The computer sleeps
    asleep: (name: string) => `${name} está dormido`,
    speakerWaits: 'El altavoz lo espera para actualizarse.',
    later: 'Cuando despierte, la actualización empezará sola.',
    itself: 'Se actualizará cuando despierte.',
    wake: { mac: 'Despertar el Mac', computer: 'Despertar el equipo' },
    waking: 'Despertando…',
    notWoke: { mac: 'El Mac no despertó. La actualización empezará sola cuando esté en línea.', computer: 'El equipo no despertó. La actualización empezará sola cuando esté en línea.' },
    whenAwake: 'Actualizar cuando despierte',
    callOff: 'Cancelar',

    // It did not go in
    failed: 'No se pudo instalar la nueva versión',
    retry: 'Reintentar',

    // Only by hand
    byHand: 'Desde aquí no se puede instalar. Junto al dispositivo verás qué hacer.',

    // The devices in their order. `first`, `next`: one of several, `only`: the only one
    inOrder: 'Dispositivos en orden',
    devices: 'Dispositivos',
    fromTo: (from: string, to: string) => `De la ${from} a la ${to}`,
    only: { itself: 'Descargará la nueva versión', mac: 'Recibirá del Mac la nueva versión', computer: 'Recibirá del equipo la nueva versión' },
    first: { itself: 'Va primero y descargará la nueva versión', speaker: 'Va primero y descargará la nueva versión', mac: 'Va primero y recibirá del Mac la nueva versión', computer: 'Va primero y recibirá del equipo la nueva versión' },
    next: { itself: 'Va después y descargará la nueva versión', mac: 'Va después y recibirá del Mac la nueva versión', computer: 'Va después y recibirá del equipo la nueva versión' },
    short: { first: 'Primero', firstSpeaker: 'Primero', next: 'Después' },
    waits: 'Espera su turno',
    waitsFor: { mac: 'Espera al Mac', computer: 'Espera al equipo' },
    downloads: 'Descargando la nueva versión',
    sends: { mac: 'El Mac le está pasando la nueva versión', computer: 'El equipo le está pasando la nueva versión' },
    installs: 'Instalando la nueva versión',
    restarts: 'Reiniciando',
    tries: 'Probando la nueva versión',
    done: 'Listo',
    sleeps: 'Dormido',
    sleepsLater: 'Dormido, se actualizará cuando despierte',
    unknown: 'Sin conexión',

    // Under the list
    willRestart: 'DuoWave se reiniciará durante la actualización.',
    willRestartEach: 'DuoWave se reiniciará en cada dispositivo durante la actualización.',
    keepOn: { mac: 'No apagues el Mac mientras dura la actualización.', computer: 'No apagues el equipo mientras dura la actualización.' },
    goesBack: (version: string) => `Si la nueva versión no se inicia en el altavoz, este volverá por sí solo a la ${version}.`,
    whyFirst: { mac: 'El Mac le pasa la nueva versión al altavoz, por eso va primero.', computer: 'El equipo le pasa la nueva versión al altavoz, por eso va primero.' },
    phoneApp: (store: string) => `La app del teléfono se actualiza a través de ${store}.`,
    trialTrying: (version: string, until: string) =>
        `El altavoz está probando la versión ${version} hasta las ${until}. Si no se inicia, el altavoz volverá por sí solo a la versión anterior.`,
    trialWaiting: 'La nueva versión pasó la prueba. DuoWave se reiniciará durante un par de segundos cuando el altavoz se quede en silencio.',
    trialStuck: (version: string, why: string) => `La versión ${version} funciona, pero no se guardó en el altavoz. ${why}`,
    trialAppsPaused: 'Durante la prueba, las apps del altavoz están desactivadas. Después se activarán solas.',

    // “More”: `inside` is what is in it, with commas between
    inside: { check: 'comprobar ahora', auto: 'actualizar el altavoz automáticamente', alone: { mac: 'actualizarlo sin el Mac', computer: 'actualizarlo sin el equipo' }, notes: 'novedades de esta versión' },
    checkNow: 'Comprobar ahora',
    auto: 'Actualizar el altavoz automáticamente',
    autoSub: { mac: 'Cuando el Mac se actualice, él mismo le pasará la nueva versión al altavoz', computer: 'Cuando el equipo se actualice, él mismo le pasará la nueva versión al altavoz' },
    alone: { mac: 'Actualizar el altavoz sin el Mac', computer: 'Actualizar el altavoz sin el equipo' },
    aloneSub: 'Él mismo descargará la nueva versión',
    aloneTitle: { mac: '¿Actualizar el altavoz sin el Mac?', computer: '¿Actualizar el altavoz sin el equipo?' },
    aloneText: {
        mac: 'Normalmente el Mac le pasa la nueva versión al altavoz. Sin él, el propio altavoz la descargará, comprobará su firma y la probará. Si la nueva versión no se inicia, el altavoz volverá a la anterior. Cuando el Mac esté en línea, actualiza DuoWave también en él.',
        computer: 'Normalmente el equipo le pasa la nueva versión al altavoz. Sin él, el propio altavoz la descargará, comprobará su firma y la probará. Si la nueva versión no se inicia, el altavoz volverá a la anterior. Cuando el equipo esté en línea, actualiza DuoWave también en él.',
    },

    // The strip over a place
    strip: 'Nueva versión de DuoWave',
    about: (name: string, what: string) => `${name}. ${what}`,
    open: 'Detalles',
    hide: 'Ocultar hasta la próxima versión',
};

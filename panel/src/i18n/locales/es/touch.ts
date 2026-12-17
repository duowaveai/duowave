// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/touch.ts (a person who checked it writes «// checked» here).
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'paso', other: 'pasos' });

const words: PartialTranslation<typeof ru> = {
    reading: 'Leyendo…',
    notHere: 'El control de pantalla funciona en la app de DuoWave en un Mac con Apple silicon.',

    // Model
    modelSection: 'Modelo',
    modelTitle: 'Dexter-1',
    phaseOff: 'Apagado',
    phaseMissing: 'No descargado',
    phaseInstalling: 'Descargando',
    phaseReady: 'Descargado, dormido hasta un comando',
    onDisk: (size: string) => `${size} en disco`,
    phaseStarting: 'Iniciando',
    phaseRunning: 'En marcha',
    sleepTitle: 'El modelo se duerme',
    sleepSub: 'Un modelo dormido libera unos 4,2 GB de memoria; el primer comando tras dormir espera a que arranque, hasta un minuto.',
    sleepNeverSub: 'El modelo nunca duerme y retiene unos 4,2 GB de memoria, así que los comandos empiezan enseguida.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `Tras ${minutes} min sin comandos` : `Tras ${minutes / 60} h sin comandos`),
    sleepNever: 'Nunca',
    phaseFailed: 'No arrancó',
    download: (size: string) => `Descargar, ${size}`,
    phaseOutdated: 'Hay una versión nueva',
    update: (size: string) => `Actualizar, ${size}`,
    updateNote: (size: string) => `Salió una versión nueva de Dexter. El modelo ya está en disco: solo se descargan sus programas, ${size}.`,
    cancel: 'Cancelar',
    retry: 'Reintentar',
    stepChecking: 'Revisando el equipo',
    stepServer: "Preparando el entorno del servidor de Dexter",
    stepClient: "Preparando el entorno del cliente de Dexter",
    stepModel: (got: string, total: string) => `Descargando el modelo: ${got} de ${total}`,
    stepVerifying: 'Verificando los archivos',
    downloadNote: (size: string) =>
        `Solo se descargan Dexter-1 y su entorno, ${size}. El oído, la voz y el pensamiento son los que ya elegiste en DuoWave. Mientras el modelo trabaja ocupa unos 4,2 GB de memoria; sin comandos se duerme: cuándo, se elige abajo.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB de memoria`,
    machineChip: 'Mac',
    checkAgain: 'Revisar otra vez',
    notThisMac: 'No en este equipo: el control de pantalla necesita un Mac con Apple silicon.',
    lowMemory: 'Poca memoria: se necesitan 8 GB o más.',
    tightOn: 'Activar igual',
    tightText: (memory: number) => `La memoria está justa, ${memory} GB: el control de pantalla arrancará, pero otros programas lo notarán.`,
    paused: 'El servidor de Dexter cayó tres veces en cinco minutos y espera.',
    remove: 'Quitar el modelo',
    removeAsk: '¿Quitar el modelo Dexter-1?',
    removeText: 'Se van el modelo y su entorno. Solo una nueva descarga los trae de vuelta.',

    // Permissions
    permissionsSection: 'Permisos de macOS',
    accessibility: 'Accesibilidad',
    accessibilitySub: 'Hacer clic y escribir en otros programas.',
    screen: 'Grabación de pantalla',
    screenSub: 'Ver la pantalla para saber dónde hacer clic.',
    allowed: 'Permitido',
    allow: 'Permitir',
    permissionHint: 'Si el sistema no preguntó, activa DuoWave en los Ajustes del Sistema que se abrieron. La grabación de pantalla puede funcionar solo tras reiniciar DuoWave.',

    // Shared with DuoWave
    sharedSection: 'Compartido con DuoWave',
    thinkingTitle: 'Pensamiento para la pantalla',
    thinkingNone: 'Ningún modelo elegido: elige uno en «Modelo».',
    online: 'por internet',
    noPictures: 'Este modelo no ve imágenes. El control de pantalla necesita uno que sí las vea.',
    hearingVoice: 'Oído y voz de las respuestas',
    hearingVoiceSub: 'Los mismos que en «Voz y oído».',
    open: 'Abrir',

    // How to call it
    callSection: 'Cómo llamarlo',
    keyTitle: 'Su propia tecla',
    keySub: 'Mantenla pulsada y habla: la frase se convierte enseguida en un comando para la pantalla.',
    keyChange: 'Cambiar',
    keyTaken: 'Otra programa usa esta tecla: elige otra.',
    keyUnreadable: 'Esto no se lee como una tecla: elige otra.',
    voiceTitle: 'Por voz',
    voiceSub: 'Empieza con «En el ordenador»: «En el ordenador, abre Notas». O pulsa «Controlar por voz»: cada frase será un comando hasta que digas «suficiente».',
    listen: 'Controlar por voz',
    listeningTitle: 'Escuchando comandos',
    listeningSub: 'Cada frase es un comando para la pantalla. Di «suficiente» o pulsa el botón para terminar.',
    listenStop: 'Suficiente',
    listenOnTitle: 'Seguir escuchando tras un comando',
    listenOnSub: 'Tras un comando por voz, el micrófono sigue encendido. Mientras la pantalla trabaja, puedes corregirla, preguntar «¿qué haces?» o decir «luego …». Di «suficiente» para terminar.',
    aloudTitle: 'Responder en voz alta',
    aloudSub: 'La pantalla dice sus respuestas en voz alta. Si lo apagas, se ven en la isla y una notificación avisa cuando el trabajo termina.',
    commandTitle: 'O escríbelo',
    commandPlaceholder: 'Por ejemplo: abre Notas y crea una nota «Comprar pan»',
    commandGo: 'Hacerlo',
    commandTry: 'Probar sin pulsar',
    commandTryHint: 'Un paso en la pantalla real: lo que el modelo pulsaría se marca en ella, nada se pulsa',

    // Safety
    safetySection: 'Seguridad',
    mayTitle: 'Qué se permite en la pantalla',
    maySub: 'Enviar, comprar o eliminar: solo con tu sí.',
    whoTitle: 'Quién puede llamarlo por voz',
    whoValue: 'Solo tú',
    whoStations: 'Tú y los altavoces del hogar',
    whoSub: 'Desde este Mac: con su propia tecla, el botón y las palabras «En el ordenador …». Desde los altavoces, no.',
    whoStationsSub: 'Desde este Mac y desde los altavoces del hogar: «Alice, en el ordenador …».',
    whoStationsWarn: 'Todavía no se distinguen las voces: cualquiera cerca de un altavoz podría darle un comando a la pantalla.',
    phonesTitle: 'Teléfonos',
    phonesSub: 'Comandos de voz para la pantalla desde los teléfonos del hogar, en casa y fuera. Enviar, comprar o eliminar, solo en este Mac.',

    // A work acts
    actingTitle: 'DuoWave está controlando la pantalla',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} hechos` : line),
    actingStarted: 'Empezando',
    stop: 'Detener',
    escapeHint: 'Escape o tu propio ratón también lo detienen.',

    // The rights sheet
    rightAct: 'Hacer clic y escribir',
    rightActSub: 'En las apps que no tienen su propia regla abajo.',
    rightOpen: 'Abrir apps',
    rightDangerous: 'Enviar, comprar, eliminar',
    rightDangerousSub: 'Solo con tu «sí» en la ventana de DuoWave: nunca por voz, nunca en la píldora.',
    rightOnline: 'Mostrar la pantalla a un modelo por internet',
    rightOnlineSub: 'Cuando el pensamiento corre fuera de este Mac, las capturas van allí.',
    passwords: 'Contraseñas y datos de tarjetas',
    passwordsSub: 'Solo tú las escribes.',
    never: 'Nunca',
    appsTitle: 'Apps',
    appsNone: 'Aquí aparece una regla tras responder «Siempre» a la pregunta «¿Hacer clic y escribir en …?». La pregunta llega cuando «Hacer clic y escribir» está en «Preguntar».',
    appRemove: 'Quitar',
    neverApps: 'DuoWave, Acceso a Llaveros y Contraseñas: nunca, diga lo que diga la hoja.',
    limitsTitle: 'Límites',
    steps: 'Pasos por comando',
    minutes: 'Minutos por comando',

    // The key
    keyWindow: 'La tecla del control de pantalla',
    keyRecord: 'Grabar',
    keyPress: 'Pulsa la combinación',
    keyCancel: 'Cancelar',
    keyNeedsModifier: 'Necesita una combinación con ⌃, ⌥ o ⌘.',
    keyUnknown: 'Esta tecla no se puede usar.',
    keyDefault: (label: string) => `Como antes: ${label}`,
    keyHint: 'Mantenla pulsada mientras hablas. La sueltas y DuoWave empieza.',

    // The switch
    onTitle: 'Control de pantalla en este Mac',
    onSub: 'DuoWave hace clic y escribe en la pantalla a tu comando. El modelo Dexter-1 corre en este Mac.',
    experimental: 'Función experimental',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Pasos del comando',
    notesTitle: 'Notas para apps',
    notesSub: 'Pistas que DuoWave lee mientras trabaja en una app.',
    notesHint: 'Cada línea es una nota, hasta cinco por app. Las notas nunca reemplazan las preguntas de «Qué se permite en la pantalla».',
    notesNoApps: 'Las apps aparecen aquí cuando DuoWave haya trabajado en ellas y respondas «Siempre».',
    notesPlaceholder: 'Por ejemplo: responde solo en chats privados',
    notesSave: 'Guardar',
    notesCancel: 'Cancelar',
    notesDelete: 'Borrar las notas',
    notesWith: 'Con notas',
    notesAdd: 'Añadir una app',
    notesPick: 'Elige una app',
    // The layer over the screen: the question in place
};

export default words;

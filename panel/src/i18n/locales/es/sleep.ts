// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/sleep.ts (a person who checked it writes «// checked» here).
import { formatList, plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sleep';

const conversations = (n: number) => `${n} ${plural(n, { one: 'conversación', other: 'conversaciones' })}`;

const words: PartialTranslation<typeof ru> = {
    nightManual: (day: string, time: string) => `Sueño manual · ${day}, ${time}`,
    nightAt: (day: string) => `Noche del ${day}`,
    running: 'En curso…',
    rolledBack: 'Se deshizo. Todo lo que hizo se devolvió.',
    didNothing: 'No hizo nada.',
    stateDone: 'hecho',
    stateNothing: 'sin trabajo',
    stateWaiting: 'esperando',
    stateFailed: 'falló',
    orderMerge: (said: string) => `Duplicado unido: ${said}`,
    orderClose: (said: string) => `Ya no es así: ${said}`,
    orderPast: (said: string) => `Movido al historial: ${said}`,
    orderDate: (said: string) => `Una fecha en vez de «mañana»: ${said}`,
    orderAlias: (summary: string) => `Otro nombre: ${summary}`,
    orderImportance: (said: string) => `Importancia recalculada: ${said}`,
    orderRewrite: (said: string) => `Reescrito: ${said}`,
    quote: (text: string) => `«${text}»`,
    diary: (name: string, day: string) => `Diario: ${name} · ${day}`,
    homeSummary: (day: string) => `Resumen del día para el hogar · ${day}`,

    offTitle: 'La reflexión está apagada',
    offAbout:
        'Actívala y de noche la memoria piensa las conversaciones del día: une duplicados, cierra lo obsoleto y escribe un resumen del día. Por la mañana hay un informe aquí, y cualquier cambio se puede deshacer.',
    turnOn: 'Activar',
    nights: 'Noches',
    sleeping: 'Durmiendo…',
    runNow: 'Dormir ahora',
    sleepAt: (time: string, owner: string) => `El sueño empieza a las ${time} según el reloj de ${owner}, si una parte activa tiene trabajo.`,
    sleepingNow: 'Durmiendo ahora.',
    pendingList: (n: number) => `Esperando la reflexión: ${conversations(n)}.`,
    pickModel: 'Elige el modelo de memoria',
    reading: 'Leyendo…',
    noNights: 'Todavía no hay noches. Una noche sin conversaciones pasa sin trabajo.',
    unfinished: 'sin terminar',

    nightTitle: 'Noche',
    rollbackTitle: '¿Deshacer la noche?',
    rollbackText: (parts: string[]) =>
        parts.length === 0
            ? 'Todo lo hecho esta noche vuelve a como estaba, y lo que la noche leyó, la siguiente noche lo lee de nuevo.'
            : parts.length === 1
              ? `Todo lo que esta noche hizo la parte del sueño «${parts[0]}» vuelve a como estaba, y lo que leyó, la siguiente noche lo lee de nuevo.`
              : `Todo lo que esta noche hicieron las partes del sueño ${formatList(parts.map((part) => `«${part}»`))} vuelve a como estaba, y lo que leyeron, la siguiente noche lo lee de nuevo.`,
    rollbackOk: 'Deshacer',
    undone: 'deshecho',
    undo: 'Deshacer',
    span: (from: string, to: string) => `${from}–${to}`,
    spanSince: (from: string) => `desde ${from}`,
    headManual: (day: string) => `Sueño manual, ${day}`,
    headNight: (day: string) => `Noche del ${day}`,
    runningSpan: (span: string) => `En curso ${span}`,
    attempts: (n: number) => `intentos: ${n}`,
    thought: (n: number) => `pensado: ${conversations(n)}`,
    rollBackNight: 'Deshacer la noche',
    rolledBackAt: (time: string) =>
        `La noche se deshizo a las ${time}. Todo lo que hizo se devolvió, y lo que leyó, la siguiente noche lo lee de nuevo.`,
    parts: 'Partes del sueño',
    partsRunning: 'Las partes del sueño siguen trabajando…',
    partsSilent: 'Las partes del sueño no dijeron nada.',
    orderGroup: (n: number) => `Orden · ${n}`,
    lessonsGroup: (n: number) => `Lecciones de tareas · ${n}`,
    lessonsAbout: 'Una lección se usa en las tareas de la carpeta solo cuando se acepta. Una rechazada no se vuelve a proponer.',
    lessonAccept: 'Aceptar',
    lessonReject: 'Rechazar',
    lessonWaits: 'esperando decisión',
    lessonAccepted: 'aceptada',
    lessonRejected: 'rechazada',
    lessonClosed: 'ya no es así',
    lessonNoFolder: 'la carpeta ya no existe',
    notesGroup: (n: number) => `Resúmenes del día · ${n}`,
    summaryOrDiary: 'Un resumen o un diario',
    nextStep: 'Las conclusiones, las lecciones de los personajes y los planes de mañana llegan con el siguiente paso de la reflexión.',

    cloudTitle: '¿Pensar en la nube?',
    cloudText: (title: string) => `Las conversaciones que piensa la memoria irán a ${title}. Un modelo en casa no lo necesita.`,
    cloudOk: 'Permitir',
    brainName: 'el modelo de las respuestas',
    nowThinking: (title: string, model: string, where: string) => `Ahora piensa ${title}, ${model}, ${where}`,
    whereCloud: 'en la nube. Lo que piensa va allí.',
    whereHome: 'en casa. No sale nada.',
    noHomeModel: 'No hay modelo en casa, así que la memoria espera. Elige uno de la nube en la lista o añade uno en casa.',
    noBrainModel: 'No hay modelo elegido en la página «Modelo», así que la memoria espera.',
    modelGone: 'Este modelo ya no está en la página «Modelo», así que la memoria espera. Elige otro.',
    modelTitle: 'Modelo de memoria',
    modelAbout:
        'Piensa por la memoria: la reflexión de noche, y luego el repaso de conversaciones. Se elige aparte del modelo de las respuestas, en casa o en la nube.',
    addHomeModel: 'Un modelo en casa se añade en la página «Modelo»: Ollama o LM Studio en este equipo.',
    optionHome: 'Propio, en casa',
    optionHomeIs: (title: string, model: string) => `Propio, en casa: ${title}, ${model}`,
    optionBrain: 'Igual que las respuestas',
    optionBrainIs: (title: string, model: string) => `Igual que las respuestas: ${title}, ${model}`,
    optionModel: (title: string, model: string) => `${title}, ${model}`,
    groupHome: 'En casa',
    groupCloud: 'En la nube',
    notInBrain: (model: string) => `${model}: no está en la página «Modelo»`,

    settingsTitle: 'Sueño y reflexión',
    waitingHere: 'Espera el modelo de memoria. Se elige arriba, en «Cómo recuerda».',
    thinkerUsing: (title: string, model: string, cloud: boolean) =>
        `Piensa el modelo de memoria ${title}, ${model}, ${cloud ? 'en la nube' : 'en casa'}.`,
    sleepLabel: 'Sueño',
    sleepAbout: (owner: string, zone: string | null) =>
        `De noche, en una hora tranquila según el reloj de ${owner}${zone ? ` (${zone})` : ''}, si una parte activa tiene trabajo.`,
    sleepTimeLabel: 'Hora de sueño',
    runNowTitle: 'Dormir ahora',
    runNowAbout: 'Ejecutar el sueño sin esperar a la noche.',
    runShort: 'Ejecutar',
    reflection: 'Reflexión',
    reflectionDefault: 'Apagada por defecto.',
    reflectionAbout:
        'De noche piensa las conversaciones del día. Por la mañana el informe está en «Durante la noche», cualquier cambio se puede deshacer, y toda la noche se puede revertir.',
    partOrder: 'Orden',
    partOrderAbout:
        'Une duplicados, cierra lo obsoleto, enlaza otros nombres, convierte «mañana» en fechas, lleva lo pasado al historial y recalcula la importancia.',
    partDay: 'Resumen del día',
    partDayAbout: 'Escribe un resumen corto para el hogar y una entrada en el diario del personaje que habló, con su voz.',
    workLessons: 'Lecciones de tareas',
    workLessonsDefault: 'Apagadas por defecto.',
    workLessonsAbout:
        'De noche lee lo que pasó en las carpetas de trabajo durante el día y propone lecciones: cómo se ejecutan las pruebas aquí, dónde hay una trampa, qué corrigió la persona. Por la mañana se aceptan o rechazan en «Durante la noche».',
    senseLessons: 'Sense aprende',
    senseLessonsDefault: 'Apagado por defecto.',
    senseLessonsAbout:
        'De noche busca en el registro de eventos dónde corregiste Sense y la ventana de conversación, y propone ejemplos y ajustes de umbrales. Se aceptan en Ajustes → Sense.',
    senseGroup: (n: number) => `Sense aprende · ${n}`,
    senseAbout: 'Lo que encontró solo se usa cuando se acepta en Ajustes → Sense (o con «Aplicar solo» activado allí).',
    senseStates: {
        proposed: 'esperando decisión',
        applied: 'en uso',
        rejected: 'rechazado',
        removed: 'quitado',
        reset: 'devuelto a como estaba',
        rolled_back: 'deshecho',
        gone: 'ya no se guarda',
    },
    senseWindow: 'ventana',
    nextStepShort: 'Las conclusiones, las lecciones de los personajes y los planes de mañana llegan con el siguiente paso.',
};

export default words;

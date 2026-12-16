// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const es: PartialTranslation<typeof ru> = {
    reading: 'Leyendo…',
    // «How it learns»
    learnTitle: 'Cómo aprende',
    learn: 'Aprender de noche',
    learnAbout:
        'De noche, el sueño busca en el registro de eventos dónde corregiste Sense o la ventana de conversación, y encuentra ejemplos y cambios de umbrales — con reglas simples, sin modelo. Se puede iniciar una noche ahora en Memoria → Sueño.',
    learnOff: 'Apagado: Sense decide como dice el código.',
    apply: 'Aplicar solo',
    applyAbout: 'Lo que encuentra una noche se usa de inmediato y se puede quitar aquí. Apagado: cada cosa espera «Aceptar».',
    onlySee: 'Solo quien puede cambiar los ajustes puede cambiar esto.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `Esperando una decisión · ${n}`,
    waitingAbout: 'Hasta que se acepte, Sense no lo usa.',
    accept: 'Aceptar',
    reject: 'Rechazar',
    acceptAll: 'Aceptar todo',
    rejectAll: 'Rechazar todo',
    // «In use»
    inUseTitle: 'En uso',
    noneInUse: 'Aún nada: Sense decide como dice el código.',
    remove: 'Quitar',
    reset: 'Volver como estaba',
    resetTitle: '¿Volver como estaba?',
    resetText:
        'Todos los ejemplos y cambios de umbrales que ahora están en uso se van, y Sense vuelve a decidir como dice el código. Lo que espera una decisión se queda.',
    resetOk: 'Volver',
    // An example
    forSense: 'Sense',
    forWindow: 'Ventana de conversación',
    rights: {
        self: 'responder sola',
        new: 'una tarea nueva para el agente',
        work: 'a la tarea de la que se habla',
        take: 'dicho al hogar: tómalo',
    },
    whys: {
        undone: 'la tarea se detuvo enseguida',
        moved: 'las palabras se pasaron a otra tarea',
        gave_away: 'la cara entregó la tarea por sí sola',
        asked_agent: 'se pidió al agente',
        again: 'repetido con la palabra de activación',
    },
    // Thresholds
    thresholdsTitle: 'Umbrales',
    thresholdsAbout:
        'Una noche mueve un umbral como mucho 0,05 y solo tras 20 decisiones desde su último cambio: los errores por encima lo suben, las respuestas «sola» corregidas justo por debajo lo bajan.',
    keys: {
        agent: 'Dar al agente',
        small: (lang: string) => `Modelo pequeño · ${lang}`,
        seat: (lang: string) => `Asiento de Sense · ${lang}`,
    },
    keyAbout: {
        agent: 'Qué tan segura debe estar Sense para dar una tarea al agente por sí sola.',
        small: 'Qué tan seguro debe estar el modelo pequeño para que su respuesta valga.',
        seat: 'Qué tan seguro debe estar el modelo del asiento de Sense para que su respuesta valga.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · en el código ${code}` : `${now}, como en el código`),
    bounds: (min: string, max: string) => `de ${min} a ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name}: ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `errores sobre el umbral: ${wrong}, corregidos bajo él: ${missed}, decisiones: ${decisions}`,
    removeMove: (then: string) => `Quitar — vuelve a ${then}`,
    // «Last 7 days»
    weekTitle: 'Últimos 7 días',
    weekAbout: 'Del registro de eventos.',
    picks: 'A dónde fueron las palabras',
    by: {
        sense: 'Sense',
        face: 'La cara',
        reader: 'Lectura de frases',
        rules: 'Reglas',
    },
    decisions: 'Decisiones de Sense',
    corrections: 'Correcciones',
    moved: 'Palabras movidas',
    receipts: 'Dijo «hecho» sin nada que lo respalde',
    offers: 'Ofreció dar al agente',
    offersLine: (yes: number, no: number, late: number) => `sí ${yes} · no ${no} · tarde ${late}`,
    window: 'Ventana de conversación',
    windowLine: (taken: number, dropped: number, missed: number) => `tomó ${taken} · no tomó ${dropped} · en vano ${missed}`,
};

export default es;

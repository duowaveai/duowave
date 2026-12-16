// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/journal.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/journal';

const es: PartialTranslation<typeof ru> = {
    keepNone: 'No conservar',
    keepWeek: 'Una semana',
    keepMonth: 'Un mes',
    keepYear: 'Un año',
    keepDays: (days: number) => `${days} d`,
    noSessions: 'El hub no devolvió sesiones. Inténtalo más tarde.',

    stationTitle: 'Altavoz',
    disconnected: (ago: string) => `desconectado ${ago}`,
    connected: (ago: string) => `conectado ${ago}`,
    firmware: 'firmware',
    events: 'eventos',
    canSpeak: 'puede hablar',
    yandexOn: 'La nube del altavoz está conectada',
    yandexOff: 'Sin nube del altavoz',

    noWords: 'Sin palabras',
    quote: (text: string) => `«${text}»`,
    quotePartial: (text: string) => `«${text}…»`,
    playAt: (time: string) => ` a las ${time}`,
    noSteps: 'Sin pasos: la solicitud terminó antes de empezar.',

    keepLabel: 'Conservar el diario',
    keepAria: 'Cuánto tiempo conservar el diario de solicitudes',
    deleteAllNow: 'Todo el diario de solicitudes se eliminará ahora.',
    deleteOlderNow: (days: number) => `Las solicitudes de más de ${days} d se eliminarán ahora.`,
    delete: 'Eliminar',

    requests: 'Solicitudes',
    notKept: 'no se conservan',
    keptFor: (days: number) => `se conservan ${days} d`,
    emptyStation: 'Nada por ahora. Pregúntale al altavoz y la solicitud aparecerá aquí mientras responde.',
    emptyComputer: 'Nada por ahora. Toca «Hablar» y pregunta, y la solicitud aparecerá aquí mientras DuoWave responde.',
    loading: 'Cargando…',
    more: 'Más',

    noRightStation: 'Lo que se le dijo al altavoz lo ve cualquiera a quien el administrador le dio permiso del diario.',
    noRightComputer: 'Lo que se le dijo a DuoWave lo ve cualquiera a quien el administrador le dio permiso del diario.',
    unsupported: 'Aún no compatible',
    unsupportedEmpty: 'Vacío: todo lo que se pidió lo atendió alguien.',
    opened: (activator: 'word' | 'button' | 'answer' | 'text', name?: string) =>
        activator === 'word' ? `por la palabra «${name ?? '…'}»` : activator === 'button' ? 'por el botón' : activator === 'answer' ? 'una respuesta a una pregunta' : 'escrito',
    firstWord: (time: string) => `primera palabra en ${time}`,
    tokens: (input: number, output: number, cached: number, rounds: number) =>
        `tokens ${input} → ${output}${cached ? `, ${cached} de la caché` : ''}${rounds > 1 ? `, ${rounds} rondas` : ''}`,
    deal: (seat: string, model: string, money: string) => [seat, model, money].filter(Boolean).join(' · '),

    thinkingTitle: 'Pensando',
    thinkingCard: (tokens: string, n: number) => `tarjeta ${tokens} ${plural(n, { one: 'token', other: 'tokens' })}`,
    thinkingFast: (step: string) => `ruta rápida: ${step}`,
    thinkingOpened: (groups: string) => `abierto: ${groups}`,
    thinkingRounds: (n: number) => `${n} ${plural(n, { one: 'ronda', other: 'rondas' })}`,
    thinkingFirstWord: (time: string) => `primera palabra ${time}`,
    thinkingShadow: {
        hit: 'tarjeta en la sombra: bastaría',
        miss: 'tarjeta en la sombra: no bastaría',
        none: 'tarjeta en la sombra: no hacen falta herramientas',
    },
    thinkingWaits: (n: number) => `esperas: ${n}`,
    thinkingNext: {
        cut: 'interrumpió',
        repeated: 'repitió',
        not_that: 'no es eso',
        answered: 'respondió la pregunta',
    },
    thinkingGroups: {
        weather: 'clima',
        news: 'noticias',
        calendar: 'calendario',
        timers: 'temporizadores',
        alarms: 'alarmas',
        memory: 'memoria',
        works: 'tareas',
        music: 'música',
        radio: 'radio',
        sound: 'sonido',
    },
};

export default es;

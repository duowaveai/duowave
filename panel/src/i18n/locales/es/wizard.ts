// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/wizard.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/wizard';

const es: PartialTranslation<typeof ru> = {
    quote: (name: string) => (/[«“]/.test(name) ? name : `«${name}»`),
    title: (name: string) => `Instalar ${name}`,
    lead: 'Instalaré todo lo que necesita y te avisaré cuando puedas llamarlo.',
    what: 'Qué se instalará',
    rights: 'Permitir todo ahora',
    cancel: 'Ahora no',
    start: 'Instalar todo',
    close: 'Cerrar',
    hide: 'Ocultar',
    retry: 'Reintentar',
    open: 'Abrir',
    later: 'Continúa desde la tarjeta de la app: el asistente muestra dónde se detuvo.',
    resume: 'Continuar la instalación',

    sizeMb: (mb: number) => `${mb} MB`,

    stepCharacter: (name: string) => `${name} responderá en casa`,
    stepVoice: 'La voz en la computadora',
    stepApp: (name: string) => `${name} se está iniciando`,


    sayWord: (word: string) => `Di: «${word}, ¿cómo estás?»`,
    sayPhrase: (word: string, phrase: string) => `Di: «${word}, ${phrase}»`,
    vpnPhrase: 'enciende la VPN',
    readyApp: (name: string) => `Listo: ${name} está en marcha`,
    settling: (name: string) => `${name} todavía se está ajustando`,
    settlingModel: (name: string, percent: number) => `${name} se está ajustando · modelo ${percent} %`,
    settlingVoice: (name: string, percent: number) => `${name} se está ajustando · voz ${percent} %`,
    settlingStalled: (name: string) => `${name} se está ajustando · la descarga se detuvo: reintentando`,
    settlingAway: (name: string) => `${name} se está ajustando · esperando la computadora`,
    settlingFailed: (name: string) => `${name}: la voz no se instaló`,
    settlingTitle: (name: string) => `${name} se está ajustando`,
    settlingAbout: 'El personaje y su palabra ya están listos. La voz se instala en la computadora: hasta entonces responde la voz anterior, y la nueva se activa sola.',
    settlingModelRow: 'Modelo de voz',
    settlingModelWait: 'preparando la descarga',
    settlingModelDone: 'instalado',
    settlingAwayLong: 'la computadora no está conectada: continúa cuando vuelva',
    settlingVoiceRow: 'Voz del personaje',
    settlingVoiceOn: 'activándose',
    settlingVoiceLater: 'después del modelo',
    settlingDrop: 'Dejar de vigilar',
    settlingNothingToRetry: 'Nada que reintentar: la voz ya no espera el modelo.',
    pillWaits: (name: string) => `${name} — esperando al altavoz`,
    pillPreparing: (name: string) => `${name} — preparando en el altavoz`,
    pillBlocked: (name: string) => `${name}: el altavoz no puede descargar su paquete`,
    blockedTitle: (name: string) => `${name} aún no se instala`,
    blockedText: (why: string) => `El altavoz no puede descargar el paquete con este personaje. Reintento cada dos minutos. El motivo: ${why}`,
    /** The speaker did not say why the feed cannot be read. */
    blockedAny: 'la fuente no responde',
    blockedDrop: 'No instalar',
    blockedKeep: 'Esperar',
    pillGoing: (name: string, percent: number) => `Instalando ${name}, ${percent} %`,
    pillMany: (count: number, percent: number) => `Instalando ${count} ${plural(count, { one: 'app', other: 'apps' })}, ${percent} %`,
    pillStopped: (how: string, name: string) => `${how}: ${name}`,
    pillDone: (name: string) => `Listo: ${name}`,
    engineSection: 'Modelo de voz',
    engineOnReady: (engine: string) => `La voz en ${engine} — ya está instalada`,
    engineOther: 'Elegir otra',
    engineReady: 'ya está en la computadora',
    engineLoading: (percent: number) => `descargando · ${percent} %`,
    engineMissing: (gb: string, ram: string) => `descarga ${gb} GB · RAM unos ${ram} GB`,
    engineWay: { snapshot: 'la voz ya está grabada para él', reference: 'toma la voz de una muestra', none: '' },
    engineNoRoom: (need: string, free: string) => `no cabe: necesita ${need} GB, hay ${free} GB libres`,
    diskSome: (names: string[], free: string, fit: string, size: string | null) =>
        `${free} GB libres en la computadora: ${names.join(' y ')} no ${names.length > 1 ? 'caben' : 'cabe'}. ${fit} ${size ? `cabe — ${size} GB` : 'ya está instalado'}.`,
    diskNone: (free: string, smallest: string, need: string, more: string) =>
        `La computadora tiene ${free} GB libres. El modelo más pequeño, ${smallest}, necesita ${need} GB. Libera ${more} GB más.`,
    ramShort: (need: string, free: string) => `RAM justa: la voz necesita unos ${need} GB, hay ${free} GB libres — puede ir lenta.`,
    turboAway: (computer: string) => `La computadora «${computer}» no está conectada: la voz se instala cuando despierte. La elección se conserva.`,
    stepModel: (engine: string, computer: string) => `Modelo ${engine} en «${computer}»`,
    stepVoiceOn: (name: string, computer: string) => `La voz de ${name} en «${computer}»`,
    doneTitle: 'Listo',
    alice: 'Altavoz',
};

export default es;

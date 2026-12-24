// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const words: PartialTranslation<typeof ru> = {
    attention: 'Merece un vistazo',
    hearing: 'Escucha',
    whereHere: 'aquí',
    whereHelper: 'ayudante',
    whereCloud: 'la nube',
    whereYandex: 'Yandex',
    whereAlice: 'Alice',
    voice: 'Voz',
    and: 'y',
    // The state on the right
    works: 'funciona',
    broken: 'no funciona',
    notChosen: 'no elegida',
    limit: 'límite',
    look: 'requiere atención',
    preparing: (percent: number | null) => (percent === null ? 'preparándose' : `preparándose, ${percent}%`),
    off: 'apagado',
    starting: 'iniciando',
    downloading: (percent: number | null) => (percent === null ? 'descargando' : `descargando, ${percent}%`),
    stopping: 'deteniéndose',
    failed: 'falló',
    paused: 'espera a «Reintentar»',
    notHere: 'no en este equipo',
    // Hearing
    hearHere: 'Reconoce la voz en este equipo',
    hearHereStation: 'El propio altavoz reconoce la voz',
    hearBy: (name: string) => `«${name}» reconoce la voz`,
    hearCloud: (name: string) => (name ? `La voz se reconoce en la nube, ${name}` : 'La voz se reconoce en la nube'),
    hearYandex: 'La nube del altavoz reconoce la voz',
    hearNone: 'Ahora nadie reconoce la voz',
    // Model
    whereHearing: 'Dónde se reconoce la voz',
    whereVoice: 'Dónde suena la voz',
    whereModel: 'Dónde piensa el modelo',
    whereAbout: 'El dispositivo elegido funciona mientras esté conectado. Cuando no lo está, el hogar toma el siguiente por orden.',
    whereHome: 'Como decida el hogar',
    whereHomeSub: 'Por el orden de los Turbos en «Dispositivos»',
    whereNow: 'Funciona ahora',
    whereAway: 'No conectado',
    modelAuto: (provider: string) => `${provider}, DuoWave elige solo el modelo rápido y el inteligente`,
    modelOne: (provider: string, fast: string, smart: string) => (smart && smart !== fast ? `${provider}, rápido ${fast}, inteligente ${smart}` : `${provider}, ${fast}`),
    modelTwo: (fastProvider: string, smartProvider: string) => `Rápido en ${fastProvider}, inteligente en ${smartProvider}`,
    modelEnv: (title: string, model: string) => `Desde los ajustes de inicio: ${title}, ${model}`,
    modelNone: 'Aún no se ha elegido ningún modelo',
    // Voice
    speakHere: 'Responde en voz alta en este equipo',
    speakHereStation: 'El propio altavoz responde en voz alta',
    speakBy: (name: string) => `«${name}» responde en voz alta`,
    speakCloud: (name: string) => (name ? `La voz viene de la nube, ${name}` : 'La voz viene de la nube'),
    speakAlice: 'Responde con la voz del altavoz',
    speakNone: 'Ahora nadie responde en voz alta',
    // Agent
    agentBox: 'En su propia máquina con Linux en esta computadora',
    agentElsewhere: 'Todavía no hay un agente integrado para esta computadora. Puedes conectar tu propio agente en la página «Agente».',
    // Connections
    connectedNone: 'Aún no hay nada conectado',
    connectedMore: (names: string, more: number) => `${names} y ${more} más`,
    connectedCount: (n: number) => `${n} conectados`,
    connectedZero: 'ninguno',
    // Devices
    count: (n: number) => (['uno', 'dos', 'tres', 'cuatro'][n - 1] ?? String(n)),
    hears: 'oye',
    thinks: 'piensa',
    speaks: 'habla',
    thisComputer: 'Este equipo',
    offline: (n: number) => `sin conexión: ${n}`,
    // This computer
    launchAtLogin: 'Iniciar al iniciar sesión',
    launchAtLoginSub: 'DuoWave arranca con el equipo y funciona en segundo plano.',
    keepAwake: 'Evitar que el equipo se duerma',
    keepAwakeSub: 'El agente termina sus tareas mientras no estás. La pantalla puede apagarse.',
};

export default words;

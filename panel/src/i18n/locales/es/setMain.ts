// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/setMain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setMain';

const words: PartialTranslation<typeof ru> = {
    attention: 'Merece un vistazo',
    whereYandex: 'Yandex',
    // The state on the right
    broken: 'no funciona',
    notChosen: 'no elegida',
    limit: 'límite',
    look: 'requiere atención',
    preparing: (percent: number | null) => (percent === null ? 'preparándose' : `preparándose, ${percent}%`),
    // Hearing
    // Model
    whereHearing: 'Dónde se reconoce la voz',
    whereVoice: 'Dónde suena la voz',
    whereModel: 'Dónde piensa el modelo',
    whereAbout: 'El dispositivo elegido funciona mientras esté conectado. Cuando no lo está, el hogar toma el siguiente por orden.',
    whereHome: 'Como decida el hogar',
    whereHomeSub: 'Por el orden de los Turbos en «Dispositivos»',
    whereNow: 'Funciona ahora',
    whereAway: 'No conectado',
    // Voice
    // Agent
    // Connections
    nobody: 'Nadie',
    // The models that think: DuoWave picks them, or a fast and a smart one
    modelAutoShort: 'DuoWave elige los modelos',
    modelPair: (fast: string, smart: string) => `Rápido ${fast}, inteligente ${smart}`,
    // Voice
    // Agent
    // Connections
    connectedNone: 'Aún no hay nada conectado',
    connectedMore: (names: string, more: number) => `${names} y ${more} más`,
    // Devices
    // This computer
    launchAtLogin: 'Iniciar al iniciar sesión',
    launchAtLoginSub: 'DuoWave arranca con el equipo y funciona en segundo plano.',
    launchAtLoginSub__mac: 'DuoWave arranca con el Mac y funciona en segundo plano.',
    keepAwake: 'Evitar que el equipo se duerma',
    keepAwake__mac: 'Evitar que el Mac se duerma',
    keepAwakeSub: 'El agente termina sus tareas mientras no estás. La pantalla puede apagarse.',
};

export default words;

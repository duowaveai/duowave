// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/cloudSpeech.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudSpeech';

const es: PartialTranslation<typeof ru> = {
    hearingTitle: 'Escucha en la nube',
    voiceTitle: 'Voz en la nube',
    hearingWindow: 'Escucha en la nube',
    voiceWindow: 'Voz en la nube',
    hearingAbout: 'Un servicio en internet reconoce la voz, sin los modelos del ordenador y sin la nube del altavoz. Cada frase viaja allí como una petición propia.',
    voiceAbout: 'Un servicio en internet da voz a las respuestas, sin los modelos del ordenador y sin la nube del altavoz.',
    service: 'Servicio',
    openai: 'OpenAI',
    groq: 'Groq',
    custom: 'Dirección propia',
    off: 'Desactivado',
    model: 'Modelo',
    voice: 'Voz',
    url: 'Dirección del servicio',
    urlHint: 'https://… /v1, compatible con OpenAI',
    keyOf: (service: string) => `Clave de ${service}`,
    keyShared: (service: string) => `La clave de ${service} ya está aquí: es la misma que la del modelo.`,
    keySharedNote: 'Esta clave se comparte con el modelo: una nueva la reemplaza también allí.',
    keyOwn: 'La clave se ha guardado.',
    keyOptional: 'Clave, si el servicio la pide',
    newKey: 'Nueva clave',
    save: 'Guardar',
    check: 'Comprobar',
    works: 'Funciona.',
    ready: 'funciona',
    notReady: 'sin configurar',
    fromEnv: 'Definida en el .env de DuoWave. Guárdala aquí para gestionarla desde el panel.',
    keyKept: 'La clave se guarda en la bóveda de DuoWave.',
    adminOnly: 'Solo un administrador puede configurarlo.',
    whereKey: 'Dónde obtener una clave',
    saved: 'Guardado. Funciona a partir de la siguiente frase.',
};

export default es;

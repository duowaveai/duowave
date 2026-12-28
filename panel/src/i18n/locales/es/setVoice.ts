// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const es: PartialTranslation<typeof ru> = {
    hearing: 'Escucha',
    voice: 'Voz',
    bridge: 'Escuchar por internet mientras se descarga',
    modelServing: 'Escuchando ahora',
    modelBetter: 'Más preciso para tu idioma',
    modelFirst: 'El primero para tu idioma',
    modelSub: (note: string, mb: number) => `${note}, ${mb} MB`,
    choose: 'Elegir',
    download: 'Descargar',
    downloadModel: (title: string) => `Descargar ${title}`,
    languageNeeds: (language: string) => `El idioma «${language}» necesita otro modelo`,
    languageNeedsSub: 'Se descarga una vez y arranca solo',
    allHearing: 'Todos los modelos de escucha',
    hearingModels: 'Modelos de escucha',
    where: 'Dónde funciona',
    whereCloud: 'En la nube',
    whereYandex: 'El altavoz con Yandex',
    whereNone: 'Todavía en ningún lugar',
    change: 'Cambiar',
    noVoice: 'Sin voz',
    aliceVoice: 'Altavoz',
    cloudVoice: 'Voz de la nube',
    computerVoice: 'Voz del ordenador',
    reading: 'Leyendo lo que escucha y dice ahora',
    samplePhrase: '¡Hola! Así suena la voz con la que respondo.',
};

export default es;

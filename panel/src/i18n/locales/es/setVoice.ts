// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/setVoice.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setVoice';

const es: PartialTranslation<typeof ru> = {
    hearing: 'Escucha',
    duowaveHears: 'En la nube escucha DuoWave, con tu suscripción. El sonido de tus frases irá a la nube de DuoWave.',
    bridge: 'Escuchar por internet mientras se descarga',
    choose: 'Elegir',
    downloadModel: (title: string) => `Descargar ${title}`,
    languageNeeds: (language: string) => `El idioma «${language}» necesita otro modelo`,
    languageNeedsSub: 'Se descarga una vez y arranca solo',
    change: 'Cambiar',
    aliceVoice: 'Altavoz',
    samplePhrase: '¡Hola! Así suena la voz con la que respondo.',
};

export default es;

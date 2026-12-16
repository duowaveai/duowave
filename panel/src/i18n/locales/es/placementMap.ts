// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/placementMap.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/placementMap';

const es: PartialTranslation<typeof ru> = {
    modelsTitle: 'Modelos y agentes',
    modelsSub: 'ChatGPT, DeepSeek…',
    serviceTitle: 'Servicio en la nube',
    alice: 'Altavoz',
    columnTitle: 'Altavoz',
    columnSub: 'escucha y habla',
    computerTitle: 'Computadora',
    pcOffSub: 'se puede apagar',
    pcHelpsSub: 'ayudando',
    homeSubPc: 'altavoz y computadora en tu red',
    captionPc: 'La escucha y la voz funcionan en casa, en la computadora. Solo sale el texto de la petición, hacia el modelo y el servicio en la nube.',
    homeSubStation: 'solo el altavoz, sin computadora',
    captionStation: 'El hub funciona en el propio altavoz. Escucha y habla el altavoz o la nube, como elijas, y piensa un modelo en la nube.',
    homeSubTogether: 'altavoz y computadora juntos',
    captionTogether: 'Mientras la computadora está encendida, reconoce la voz y dice las respuestas. Cuando está apagada, lo hace la nube o el altavoz, y así el altavoz nunca se queda callado.',
    capEar: 'Escucha',
    capVoice: 'Voz',
    capConn: 'Conexiones',
    silent: 'La voz no tiene a dónde ir: el hub funciona en la computadora y la computadora está dormida.',
    mapLabel: (text: string) => `Diagrama: a dónde va la voz. ${text}`,
    zoneHome: 'Hogar',
    zoneCloud: 'Nube',
    zoneCloudSub: 'por internet',
    legendHome: 'se queda en casa',
    legendNet: 'por internet',
    legendGateway: 'hub',
    legendSettings: 'ajustes',
    hears: 'Escucha',
    thinks: 'Piensa',
    speaks: 'Habla',
};

export default es;

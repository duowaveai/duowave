// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const es: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB de RAM`,
        laptop: 'portátil',
        weak: 'algo débil para modelos por sí mismo',
    },
    speaker: {
        alice: 'Alice',
        callNote: 'Cada palabra del altavoz ocupa 8–14 MB de RAM.',
    },
    mind: {
        why: {
            parakeet: 'entiende 25 idiomas europeos y va rápido en este equipo',
            parakeet__mac: 'entiende 25 idiomas europeos y va rápido en este Mac',
            whisperTurbo: 'entiende casi todos los idiomas y va bien en este equipo',
            whisperTurbo__mac: 'entiende casi todos los idiomas y va bien en este Mac',
            gigaam: 'entiende mejor el ruso y ahorra RAM',
            whisperSmall: 'ligero: no carga un equipo débil',
            whisperSmall__mac: 'ligero: no carga un Mac débil',
            piper: 'suena natural y funciona en el procesador',
            alba: 'este idioma aún no tiene voz propia, habla una en inglés',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${done} de ${total} MB`,
    },
    more: {
        phoneTitle: 'Teléfono',
        phoneLead: 'El panel y la conversación desde el teléfono. Apunta la cámara al código.',
        phoneQr: 'Mostrar el código',
        phoneNext: 'Código para el teléfono',
        speakerTitle: 'Altavoz',
        speakerLead: 'Una Yandex Station escucha y responde en la habitación.',
        speakerMac: 'El Mac pedirá acceso a la red local: así DuoWave encuentra el altavoz.',
        speakerRoot: 'El altavoz debe tener root y SSH.',
        speakerGuide: 'Cómo obtener root',
        speakerOpen: 'Buscar un altavoz',
        speakerNext: 'Buscar el altavoz',
        speakerDone: 'Conectado',
        turboLead: 'Un mini PC, un Mac mini u otro equipo se encarga del trabajo pesado: la voz, los modelos y los agentes.',
        turboOpen: 'Añadir un Turbo',
        turboWait: 'Aquí aparecerá su código de 6 dígitos. Esperando a que el equipo lo pida.',
        turboJoined: (name: string) => (name ? `«${name}» está conectado` : 'El Turbo está conectado'),
        turboNext: 'Segundo equipo',
        wordDownloads: (size: string) => `Descarga ${size}`,
        deviceTitle: 'Un dispositivo DuoWave',
        deviceLead: 'Un llavero redondo con pantalla, donde vive Deevi, que escucha y responde. Y también relojes, auriculares y todo lo que tenga micrófono.',
        soon: 'Pronto',
        again: 'Abrir',
        done: 'Listo',
    },
    done: {
        dictationOff: 'apagado',
        notChosen: 'sin elegir',
    },
};

export default es;

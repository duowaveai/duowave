// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/onbBrain.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbBrain';

const es: PartialTranslation<typeof ru> = {
    dwInviteAsk: '¿Tienes un código de invitación?',
    dwInviteLabel: 'Código de invitación',
    dwInvitePlaceholder: 's_…',
    dwInviteSave: 'Aplicar',
    dwInviteWhy: 'Escríbelo antes de iniciar sesión: el regalo de invitación se da solo en tu primer inicio de sesión en el sitio.',
    dwNoCode: 'Conectar sin código',

    keyUnknown: 'No puedo reconocer el servicio de esta clave. Añádela en «Ajustes» → «Pensamiento», donde puedes elegir el servicio tú mismo.',
    keyUnknownNote: 'No puedo reconocer el servicio de la clave. Escribe su dirección: vale cualquiera compatible con OpenAI.',
    keyUrlLabel: 'Dirección del servicio',
    keyUrlPlaceholder: 'https://api.example.com/v1',
    keyModelLabel: 'Modelo',
    keyModelPlaceholder: 'Modelo — si el servicio no indica el suyo',
    keyNeedsUrl: 'Escribe la dirección del servicio: empieza por https://.',

    localAgain: 'Comprobar de nuevo',
    localFoundNote: (model: string) => `Responde ${model}, y las preguntas nunca salen del hogar. Lo elegimos por ti; para cambiarlo, ve a «Ajustes» → «Pensamiento».`,
    localFoundBackup: (model: string, title: string) =>
        `Responde ${model}. Si el modelo en este ordenador no responde, la pregunta va al respaldo, «${title}», por internet. Para cambiarlo, ve a «Ajustes» → «Pensamiento».`,
    localFoundSmart: (model: string, title: string) =>
        `Responde ${model}; las preguntas difíciles van a «${title}» por internet. Para cambiarlo, ve a «Ajustes» → «Pensamiento».`,
    noBackup: 'Sin respaldo',

    step: {
        waitTitle: (name: string) => `Te esperamos en la página de ${name}`,
        waitNote: 'La abrimos en el navegador. Inicia sesión y pulsa «Autorizar». Aquí todo pasa solo.',
        openAgain: 'Abrir de nuevo',
        manual: '¿No volvió solo?',
        inviteSet: 'El código de invitación ya está puesto. El regalo llega con el inicio de sesión.',
        thinks: (model: string) => `Piensa ${model}`,
        connect: 'Conectar',
        hearingList: 'Qué escucha',
        hearCloud: 'Por internet',
        keyOfService: (names: string) => (names ? `Necesita la clave de un servicio: ${names}.` : 'Necesita la clave de un servicio.'),
        serviceKey: 'La clave del servicio',
        keyUnknown: 'Por esta clave no se sabe de qué servicio es. Conecta el servicio en los ajustes, en la página «Conversación».',
        voiceList: 'Con qué voz responde',
        voiceDownload: 'se descarga al elegirla',
        voicesMore: 'Más voces y tu propia voz están en los ajustes.',
        voiceDuowaveHead: 'DuoWave por suscripción',
        voiceCloudHead: 'Por internet',
        voiceBy: (service: string) => `${service}, por internet`,
        voiceCloud: 'Una voz de internet',
    },
};

export default es;

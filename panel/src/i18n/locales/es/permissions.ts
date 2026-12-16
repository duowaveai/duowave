// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const es: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Permite dos cosas a DuoWave',
    stepAboutMac:
        'macOS pregunta antes de que un programa pueda escucharte o encontrar dispositivos en tu red doméstica. Pulsa «Permitir» aquí y luego en la ventana de macOS.',
    stepTitleWindows: 'Windows está bloqueando algo',
    stepAboutWindows: 'Sin esto, DuoWave no encuentra el altavoz o no puede escucharte. Cada fila tiene un botón que lo arregla.',
    later: 'Más tarde',
    allDone: 'Todo está permitido. Seguimos.',

    localNetwork: 'Red local',
    localNetworkWhy: 'Para encontrar el altavoz y otros ordenadores de casa.',
    microphone: 'Micrófono',
    microphoneWhy: 'Para escucharte cuando pulsas «Hablar» o la tecla de conversación.',
    microphoneWhyWindows: 'Windows ha apagado el micrófono para los programas, así que DuoWave no puede escucharte.',
    firewall: 'Firewall',
    firewallWhy: 'El firewall de Windows impide que el altavoz llegue a este ordenador.',
    networkProfile: 'Red pública',
    networkProfileWhy: (names: string) =>
        `Windows marca la red «${names}» como pública. En una red así, Windows no deja que nadie llegue al ordenador.`,

    granted: 'Permitido',
    waiting: 'Esperando tu respuesta',
    ask: 'Permitir',
    open: 'Abrir ajustes',
    allowFirewall: 'Permitir en el firewall',

    noWindowMac: '¿No apareció la ventana de macOS o pulsaste «No permitir»? Abre los ajustes y activa DuoWave.',
    stepsMicrophoneWindows: 'En Configuración, activa «Acceso al micrófono» y «Permitir que las aplicaciones de escritorio accedan al micrófono».',
    stepsNetworkWindows: 'Abre la red a la que está conectado este ordenador y elige «Red privada».',
    stepsFirewall: 'Windows pedirá permiso de administrador.',
    notHere: 'Los botones solo funcionan en la app de DuoWave de este ordenador.',
    failed: 'No funcionó. Inténtalo de nuevo.',

    pictureCaption: 'Así es la ventana de macOS. Pulsa «Permitir» en ella.',
    promptLocalNetwork: '¿Permitir que «DuoWave» encuentre dispositivos en redes locales?',
    promptLocalNetworkBody: 'El gateway encuentra el altavoz en tu red doméstica y se comunica con él.',
    promptMicrophone: '«DuoWave» quiere acceder al micrófono.',
    promptMicrophoneBody: 'DuoWave te escucha cuando pulsas «Hablar» o la tecla de conversación, y graba tu voz para crear una voz propia.',
    promptDeny: 'No permitir',
    promptAllow: 'Permitir',

    guide: (section: string) => `Abre «${section}», busca DuoWave y activa su interruptor.`,
    guideMicrophone: 'Micrófono',
    guideLocalNetwork: 'Red local',
    guideDone: 'Listo. Ya puedes cerrar los ajustes.',
    guideClose: 'Cerrar la pista',

    sectionTitle: 'Permisos de este ordenador',
    sectionAbout: 'Lo que el sistema debe permitir a DuoWave. Las marcas se actualizan solas.',
    sectionEmpty: 'En este ordenador no hay nada que permitir.',

    micForComputer: 'El ordenador te escuchará directamente. Permite el micrófono.',
};

export default es;

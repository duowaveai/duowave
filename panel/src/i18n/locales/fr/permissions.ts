// French: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const words: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Autorisez deux choses pour DuoWave',
    stepAboutMac:
        'macOS demande l’autorisation avant qu’un programme puisse vous écouter ou trouver des appareils sur votre réseau domestique. Appuyez sur «Autoriser» ici, puis dans la fenêtre macOS.',
    stepTitleWindows: 'Windows bloque quelque chose',
    stepAboutWindows: 'Sans cela, DuoWave ne trouve pas l’enceinte ou ne vous entend pas. Chaque ligne a un bouton qui corrige ça.',
    later: 'Plus tard',
    allDone: 'Tout est autorisé. On continue.',

    localNetwork: 'Réseau local',
    localNetworkWhy: 'Pour trouver l’enceinte et les autres ordinateurs de la maison.',
    microphone: 'Microphone',
    microphoneWhy: 'Pour vous entendre quand vous appuyez sur «Parler» ou sur la touche de discussion.',
    microphoneWhyWindows: 'Windows a coupé le microphone pour les programmes, donc DuoWave ne vous entend pas.',
    notifications: 'Notifications',
    notificationsWhy: 'Pour vous prévenir quand une tâche est finie ou que Deevi attend votre réponse.',
    accessibility: 'Accessibilité',
    accessibilityWhy: 'Pour mettre le texte dicté dans n’importe quel programme.',
    screenRecording: 'Enregistrement de l’écran',
    screenRecordingWhy: 'Pour commander l’écran à la voix : DuoWave voit où cliquer.',
    firewall: 'Pare-feu',
    firewallWhy: 'Le pare-feu Windows empêche les autres appareils d’atteindre cet ordinateur : l’enceinte, le téléphone, un deuxième ordinateur.',
    firewallWhyLinux: 'Le pare-feu (ufw ou firewalld) empêche l’enceinte, le téléphone et le hub d’atteindre cet ordinateur et empêche de les trouver.',
    networkProfile: 'Réseau public',
    networkProfileWhy: (names: string) =>
        `Windows marque le réseau «${names}» comme public. Sur un tel réseau, Windows ne laisse personne atteindre l’ordinateur.`,

    granted: 'Autorisé',
    waiting: 'En attente de votre réponse',
    ask: 'Autoriser',
    open: 'Ouvrir les paramètres',
    allowFirewall: 'Autoriser dans le pare-feu',

    noWindowMac: 'Pas de fenêtre macOS, ou vous avez appuyé sur «Ne pas autoriser» ? Ouvrez les paramètres et activez DuoWave.',
    stepsMicrophoneWindows: 'Dans Paramètres, activez «Accès au microphone » et «Autoriser les applications de bureau à accéder à votre microphone ».',
    stepsNetworkWindows: 'Ouvrez le réseau auquel cet ordinateur est connecté et choisissez «Réseau privé ».',
    stepsFirewall: 'Windows demandera l’autorisation de l’administrateur.',
    stepsFirewallLinux: 'Le système demandera votre mot de passe. DuoWave ouvrira son port et la recherche d’appareils pour les réseaux domestiques uniquement.',
    notHere: 'Les boutons fonctionnent uniquement dans l’application DuoWave sur cet ordinateur.',
    notHere__mac: 'Les boutons fonctionnent uniquement dans l’application DuoWave sur ce Mac.',
    failed: 'Ça n’a pas marché. Réessayez.',

    pictureCaption: 'Voici à quoi ressemble la fenêtre macOS. Appuyez sur «Autoriser» dedans.',
    promptLocalNetwork: 'Autoriser « DuoWave » à trouver des appareils sur les réseaux locaux ?',
    promptLocalNetworkBody: 'La passerelle trouve l’enceinte sur votre réseau domestique et communique avec elle.',
    promptMicrophone: '« DuoWave » souhaite accéder au microphone.',
    promptMicrophoneBody: 'DuoWave vous entend quand vous appuyez sur «Parler» ou sur la touche de discussion, et enregistre votre voix pour créer votre propre voix.',
    promptDeny: 'Ne pas autoriser',
    promptAllow: 'Autoriser',
    guideIn: 'Dans Réglages Système, ouvrez',
    guideFind: 'Trouvez DuoWave et activez-le.',

    guideMicrophone: 'Microphone',
    guideLocalNetwork: 'Réseau local',
    guideNotifications: 'Notifications',
    guideAccessibility: 'Accessibilité',
    guideScreenRecording: 'Enregistrement de l’écran et de l’audio système',
    guideDoneTitle: 'Terminé',
    guideDone: 'Vous pouvez fermer les réglages.',
    guideClose: 'Fermer l’astuce',

    sectionTitle: 'Autorisations sur cet ordinateur',
    sectionTitle__mac: 'Autorisations sur ce Mac',
    sectionAbout: 'Ce que le système doit autoriser à DuoWave. Les coches se mettent à jour toutes seules.',
    sectionEmpty: 'Rien à autoriser sur cet ordinateur.',

    micForComputer: 'L’ordinateur vous écoutera lui-même. Autorisez le microphone.',
};

export default words;

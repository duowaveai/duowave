// German: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const words: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Erlauben Sie DuoWave zwei Dinge',
    stepAboutMac:
        'macOS fragt nach, bevor ein Programm Sie hören oder Geräte in Ihrem Heimnetzwerk finden darf. Drücken Sie hier auf „Erlauben“ und dann im macOS-Fenster.',
    stepTitleWindows: 'Windows blockiert etwas',
    stepAboutWindows: 'Ohne das findet DuoWave den Lautsprecher nicht oder hört Sie nicht. Jede Zeile hat eine Taste, die es behebt.',
    later: 'Später',
    allDone: 'Alles ist erlaubt. Weiter geht’s.',

    localNetwork: 'Lokales Netzwerk',
    localNetworkWhy: 'Um den Lautsprecher und andere Computer im Zuhause zu finden.',
    microphone: 'Mikrofon',
    microphoneWhy: 'Um Sie zu hören, wenn Sie „Sprechen“ oder die Sprechtaste drücken.',
    microphoneWhyWindows: 'Windows hat das Mikrofon für Programme ausgeschaltet, DuoWave hört Sie deshalb nicht.',
    firewall: 'Firewall',
    firewallWhy: 'Die Windows-Firewall lässt den Lautsprecher nicht an diesen Computer.',
    networkProfile: 'Öffentliches Netzwerk',
    networkProfileWhy: (names: string) =>
        `Windows markiert das Netzwerk „${names}“ als öffentlich. In einem solchen Netzwerk lässt niemanden an den Computer.`,

    granted: 'Erlaubt',
    waiting: 'Wir warten auf Ihre Antwort',
    ask: 'Erlauben',
    open: 'Einstellungen öffnen',
    allowFirewall: 'In der Firewall erlauben',

    noWindowMac: 'Kein macOS-Fenster erschienen, oder Sie haben „Nicht erlauben“ gedrückt? Öffnen Sie die Einstellungen und schalten Sie DuoWave ein.',
    stepsMicrophoneWindows: 'Schalten Sie in den Einstellungen „Mikrofonzugriff“ und „Desktop-Apps den Zugriff auf Ihr Mikrofon erlauben“ ein.',
    stepsNetworkWindows: 'Öffnen Sie das Netzwerk, in dem dieser Computer ist, und wählen Sie „Privates Netzwerk“.',
    stepsFirewall: 'Windows fragt nach Administratorrechten.',
    notHere: 'Die Tasten funktionieren nur in der DuoWave-App auf diesem Computer.',
    failed: 'Das hat nicht geklappt. Versuchen Sie es noch einmal.',

    pictureCaption: 'So sieht das macOS-Fenster aus. Drücken Sie darin auf „Erlauben“.',
    promptLocalNetwork: 'Darf „DuoWave“ Geräte in lokalen Netzwerken finden?',
    promptLocalNetworkBody: 'Das Gateway findet den Lautsprecher in Ihrem Heimnetzwerk und spricht mit ihm.',
    promptMicrophone: '„DuoWave“ möchte auf das Mikrofon zugreifen.',
    promptMicrophoneBody: 'DuoWave hört Sie, wenn Sie „Sprechen“ oder die Sprechtaste drücken, und nimmt Ihre Stimme für eine eigene Stimme auf.',
    promptDeny: 'Nicht erlauben',
    promptAllow: 'Erlauben',

    guide: (section: string) => `Öffnen Sie „${section}“, suchen Sie DuoWave und schalten Sie den Schalter ein.`,
    guideMicrophone: 'Mikrofon',
    guideLocalNetwork: 'Lokales Netzwerk',
    guideDone: 'Fertig. Sie können die Einstellungen schließen.',
    guideClose: 'Hinweis schließen',

    sectionTitle: 'Berechtigungen auf diesem Computer',
    sectionAbout: 'Was das System DuoWave erlauben muss. Die Häkchen aktualisieren sich von selbst.',
    sectionEmpty: 'Auf diesem Computer muss nichts erlaubt werden.',

    micForComputer: 'Der Computer hört Sie selbst. Erlauben Sie das Mikrofon.',
};

export default words;

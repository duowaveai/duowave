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
    notifications: 'Mitteilungen',
    notificationsWhy: 'Um Ihnen zu sagen, wenn eine Aufgabe fertig ist oder Deevi Ihre Antwort braucht.',
    accessibility: 'Bedienungshilfen',
    accessibilityWhy: 'Um den diktierten Text in jedes Programm einzufügen.',
    screenRecording: 'Bildschirmaufnahme',
    screenRecordingWhy: 'Um den Bildschirm per Stimme zu steuern: DuoWave sieht, wohin geklickt werden muss.',
    firewall: 'Firewall',
    firewallWhy: 'Die Windows-Firewall lässt andere Geräte nicht an diesen Computer: den Lautsprecher, das Telefon, einen zweiten Computer.',
    firewallWhyLinux: 'Die Firewall (ufw oder firewalld) hält Lautsprecher, Telefon und Hub von diesem Computer fern und verhindert, dass sie gefunden werden.',
    networkProfile: 'Öffentliches Netzwerk',
    networkProfileWhy: (names: string) =>
        `Windows markiert das Netzwerk „${names}“ als öffentlich. In einem solchen Netzwerk lässt Windows niemanden an den Computer.`,

    granted: 'Erlaubt',
    waiting: 'Wir warten auf Ihre Antwort',
    ask: 'Erlauben',
    open: 'Einstellungen öffnen',
    allowFirewall: 'In der Firewall erlauben',

    noWindowMac: 'Kein macOS-Fenster erschienen, oder Sie haben „Nicht erlauben“ gedrückt? Öffnen Sie die Einstellungen und schalten Sie DuoWave ein.',
    stepsMicrophoneWindows: 'Schalten Sie in den Einstellungen „Mikrofonzugriff“ und „Desktop-Apps den Zugriff auf Ihr Mikrofon erlauben“ ein.',
    stepsNetworkWindows: 'Öffnen Sie das Netzwerk, in dem dieser Computer ist, und wählen Sie „Privates Netzwerk“.',
    stepsFirewall: 'Windows fragt nach Administratorrechten.',
    stepsFirewallLinux: 'Das System fragt nach Ihrem Passwort. DuoWave öffnet seinen Port und die Gerätesuche nur für Heimnetzwerke.',
    notHere: 'Die Tasten funktionieren nur in der DuoWave-App auf diesem Computer.',
    notHere__mac: 'Die Tasten funktionieren nur in der DuoWave-App auf diesem Mac.',
    failed: 'Das hat nicht geklappt. Versuchen Sie es noch einmal.',

    pictureCaption: 'So sieht das macOS-Fenster aus. Drücken Sie darin auf „Erlauben“.',
    promptLocalNetwork: 'Darf „DuoWave“ Geräte in lokalen Netzwerken finden?',
    promptLocalNetworkBody: 'Das Gateway findet den Lautsprecher in Ihrem Heimnetzwerk und spricht mit ihm.',
    promptMicrophone: '„DuoWave“ möchte auf das Mikrofon zugreifen.',
    promptMicrophoneBody: 'DuoWave hört Sie, wenn Sie „Sprechen“ oder die Sprechtaste drücken, und nimmt Ihre Stimme für eine eigene Stimme auf.',
    promptDeny: 'Nicht erlauben',
    promptAllow: 'Erlauben',
    guideIn: 'Öffnen Sie in den Systemeinstellungen',
    guideFind: 'Finden Sie DuoWave und schalten Sie es ein.',

    guideMicrophone: 'Mikrofon',
    guideLocalNetwork: 'Lokales Netzwerk',
    guideNotifications: 'Mitteilungen',
    guideAccessibility: 'Bedienungshilfen',
    guideScreenRecording: 'Bildschirm- und Systemaudioaufnahme',
    guideDoneTitle: 'Fertig',
    guideDone: 'Sie können die Einstellungen schließen.',
    guideClose: 'Hinweis schließen',

    sectionTitle: 'Berechtigungen auf diesem Computer',
    sectionTitle__mac: 'Berechtigungen auf diesem Mac',
    sectionAbout: 'Was das System DuoWave erlauben muss. Die Häkchen aktualisieren sich von selbst.',
    sectionEmpty: 'Auf diesem Computer muss nichts erlaubt werden.',

    micForComputer: 'Der Computer hört Sie selbst. Erlauben Sie das Mikrofon.',
};

export default words;

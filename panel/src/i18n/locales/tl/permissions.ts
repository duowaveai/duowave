// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const tl: PartialTranslation<typeof ru> = {
    stepTitleMac: 'Payagan ang DuoWave sa dalawang bagay',
    stepAboutMac:
        'Nag-tatanong ang macOS bago makakita o makarinig ng devices sa home network mo ang isang program. Pindutin ang “Allow” dito, tapos sa window ng macOS.',
    stepTitleWindows: 'May hinaharang ang Windows',
    stepAboutWindows: 'Kapag wala ito, hindi mahanap ng DuoWave ang Speaker o hindi ka niya marinig. May button ang bawat row para ayusin ito.',
    later: 'Later',
    allDone: 'Lahat allowed na. Tuloy tayo.',

    localNetwork: 'Local network',
    localNetworkWhy: 'Para mahanap ang Speaker at iba pang computer sa bahay.',
    microphone: 'Microphone',
    microphoneWhy: 'Para marinig ka kapag pumindot ka ng “Speak” o ng talk key.',
    microphoneWhyWindows: 'Naka-off ang microphone sa mga program sa Windows, kaya hindi ka marinig ng DuoWave.',
    notifications: 'Mga Notification',
    notificationsWhy: 'Para sabihan ka kapag tapos na ang isang task o kailangan ng Deevi ng sagot mo.',
    accessibility: 'Accessibility',
    accessibilityWhy: 'Para mailagay ang dictated text sa kahit anong program.',
    screenRecording: 'Screen recording',
    screenRecordingWhy: 'Para makontrol ang screen gamit ang Boses: nakikita ng DuoWave kung saan i-click.',
    firewall: 'Firewall',
    firewallWhy: 'Hinaharangan ng Windows Firewall ang ibang device na maabot ang computer na ito: ang Speaker, ang phone, ang pangalawang computer.',
    firewallWhyLinux: 'Hinaharangan ng firewall (ufw o firewalld) ang Speaker, ang phone at ang Hub na maabot ang computer na ito, at hindi rin sila mahanap.',
    networkProfile: 'Public network',
    networkProfileWhy: (names: string) =>
        `Minarkahan ng Windows na public ang network na “${names}”. Sa ganitong network, walang pinapayagan ang Windows na makaabot sa computer.`,

    granted: 'Allowed',
    waiting: 'Hinihintay ang sagot mo',
    ask: 'Allow',
    open: 'Buksan ang settings',
    allowFirewall: 'Allow sa firewall',

    noWindowMac: 'Walang lumabas na window ng macOS, o pumindot ka ng “Don’t Allow”? Buksan ang settings at i-on ang DuoWave.',
    stepsMicrophoneWindows: 'Sa Settings, i-on ang “Microphone access” at “Let desktop apps access your microphone”.',
    stepsNetworkWindows: 'Buksan ang network na kinalalagyan ng computer na ito at piliin ang “Private network”.',
    stepsFirewall: 'Hihingi ng administrator permission ang Windows.',
    stepsFirewallLinux: 'Hihingi ang sistema ng password mo. Magbubukas ang DuoWave ng port niya at ng paghahanap ng devices para sa home networks lang.',
    notHere: 'Gumagana lang ang mga button sa DuoWave App sa computer na ito.',
    notHere__mac: 'Gumagana lang ang mga button sa DuoWave App sa Mac na ito.',
    failed: 'Hindi gumana. Subukan ulit.',

    pictureCaption: 'Ganito ang itsura ng window ng macOS. Pindutin ang “Allow” doon.',
    promptLocalNetwork: 'Payagan bang maghanap ng devices sa local networks ang “DuoWave”?',
    promptLocalNetworkBody: 'Hinanap ng gateway ang Speaker sa home network mo at nakikipag-usap dito.',
    promptMicrophone: 'Gusto ng “DuoWave” na ma-access ang Microphone.',
    promptMicrophoneBody: 'Naririnig ka ng DuoWave kapag pumindot ka ng “Speak” o ng talk key, at sine-record ang Boses mo para sa sarili mong Boses.',
    promptDeny: 'Don’t Allow',
    promptAllow: 'Allow',
    guideIn: 'Sa System Settings, buksan ang',
    guideFind: 'Hanapin ang DuoWave at i-on ito.',

    guideMicrophone: 'Microphone',
    guideLocalNetwork: 'Local Network',
    guideNotifications: 'Mga Notification',
    guideAccessibility: 'Accessibility',
    guideScreenRecording: 'Screen & System Audio Recording',
    guideDoneTitle: 'Tapos na',
    guideDone: 'Puwede mo nang isara ang settings.',
    guideClose: 'Isara ang hint',

    sectionTitle: 'Mga Permission sa computer na ito',
    sectionTitle__mac: 'Mga Permission sa Mac na ito',
    sectionAbout: 'Kung ano ang dapat payagan ng sistema sa DuoWave. Awa-awtomatikong nag-a-update ang mga tick.',
    sectionEmpty: 'Walang kailangang payagan sa computer na ito.',

    micForComputer: 'Ikaw mismo ang pakikinigin ng computer. Payagan ang microphone.',
};

export default tl;

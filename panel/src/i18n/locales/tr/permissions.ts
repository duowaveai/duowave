// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const tr: PartialTranslation<typeof ru> = {
    stepTitleMac: 'DuoWave için iki izin verin',
    stepAboutMac:
        'macOS, bir program sizi duymadan veya ev ağınızdaki cihazları bulmadan önce izin ister. Burada, ardından macOS penceresinde «İzin Ver»e basın.',
    stepTitleWindows: 'Windows bir şeyi engelliyor',
    stepAboutWindows: 'Bunsuz DuoWave Hoparlörü bulamaz veya sizi duyamaz. Her satırın yanında bunu düzelten bir düğme var.',
    later: 'Daha sonra',
    allDone: 'Her şeye izin verildi. Devam ediyoruz.',

    localNetwork: 'Yerel ağ',
    localNetworkWhy: 'Hoparlörü ve evdeki diğer bilgisayarları bulmak için.',
    microphone: 'Mikrofon',
    microphoneWhy: '«Konuş»a veya konuşma tuşuna bastığınızda sizi duymak için.',
    microphoneWhyWindows: 'Windows, programlar için mikrofonu kapatmış; bu yüzden DuoWave sizi duyamıyor.',
    notifications: 'Bildirimler',
    notificationsWhy: 'Bir İş bittiğinde veya Deevi’nin yanıtınıza ihtiyacı olduğunda haber vermek için.',
    accessibility: 'Erişilebilirlik',
    accessibilityWhy: 'Dikte edilen metni herhangi bir programa yapıştırmak için.',
    screenRecording: 'Ekran kaydı',
    screenRecordingWhy: 'Ekranı sesle yönetmek için: DuoWave nereye tıklanacağını görür.',
    firewall: 'Güvenlik duvarı',
    firewallWhy: 'Windows Güvenlik Duvarı, diğer cihazların bu bilgisayara ulaşmasını engelliyor: Hoparlör, telefon, ikinci bilgisayar.',
    firewallWhyLinux: 'Güvenlik duvarı (ufw veya firewalld), Hoparlörün, telefonun ve Hub’ın bu bilgisayara ulaşmasını ve bulunmasını engelliyor.',
    networkProfile: 'Genel ağ',
    networkProfileWhy: (names: string) =>
        `Windows, «${names}» ağını genel olarak işaretlemiş. Böyle bir ağda Windows kimsenin bilgisayara ulaşmasına izin vermez.`,

    granted: 'İzin verildi',
    waiting: 'Yanıtınız bekleniyor',
    ask: 'İzin ver',
    open: 'Ayarları aç',
    allowFirewall: 'Güvenlik duvarında izin ver',

    noWindowMac: 'macOS penceresi açılmadı mı, yoksa «İzin Verme»ye mi bastınız? Ayarları açıp DuoWave’i açın.',
    stepsMicrophoneWindows: 'Ayarlar’da «Mikrofon erişimi» ve «Masaüstü uygulamalarının mikrofonunuza erişmesine izin ver» seçeneklerini açın.',
    stepsNetworkWindows: 'Bilgisayarın bağlı olduğu ağı açın ve «Özel ağ»ı seçin.',
    stepsFirewall: 'Windows yönetici izni isteyecek.',
    stepsFirewallLinux: 'Sistem sizden parola isteyecek. DuoWave, kendi portunu ve cihaz aramasını yalnızca ev ağları için açar.',
    notHere: 'Düğmeler yalnızca bu bilgisayardaki DuoWave uygulamasında çalışır.',
    notHere__mac: 'Düğmeler yalnızca bu Mac’teki DuoWave uygulamasında çalışır.',
    failed: 'Olmadı. Yeniden deneyin.',

    pictureCaption: 'macOS penceresi böyle görünür. İçinde «İzin Ver»e basın.',
    promptLocalNetwork: '«DuoWave», yerel ağlardaki cihazları bulabilsin mi?',
    promptLocalNetworkBody: 'Ağ geçidi, Hoparlörü ev ağınızda bulur ve onunla konuşur.',
    promptMicrophone: '«DuoWave» Mikrofona erişmek istiyor.',
    promptMicrophoneBody: 'DuoWave, «Konuş»a veya konuşma tuşuna bastığınızda sizi duyar ve kendi sesiniz için sesinizi kaydeder.',
    promptDeny: 'İzin Verme',
    promptAllow: 'İzin Ver',
    guideIn: 'Sistem Ayarları’nda şunu açın:',
    guideFind: 'DuoWave’i bulun ve açın.',

    guideMicrophone: 'Mikrofon',
    guideLocalNetwork: 'Yerel Ağ',
    guideNotifications: 'Bildirimler',
    guideAccessibility: 'Erişilebilirlik',
    guideScreenRecording: 'Ekran ve Sistem Ses Kaydı',
    guideDoneTitle: 'Bitti',
    guideDone: 'Ayarları kapatabilirsiniz.',
    guideClose: 'İpucunu kapat',

    sectionTitle: 'Bu bilgisayardaki izinler',
    sectionTitle__mac: 'Bu Mac’teki izinler',
    sectionAbout: 'Sistemin DuoWave’e vermesi gereken izinler. İşaretler kendi kendine güncellenir.',
    sectionEmpty: 'Bu bilgisayarda izin verilecek bir şey yok.',

    micForComputer: 'Bilgisayar sizi kendisi duyacak. Mikrofona izin verin.',
};

export default tr;

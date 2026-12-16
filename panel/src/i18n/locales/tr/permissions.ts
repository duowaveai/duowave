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
    firewall: 'Güvenlik duvarı',
    firewallWhy: 'Windows Güvenlik Duvarı, Hoparlörün bu bilgisayara ulaşmasını engelliyor.',
    networkProfile: 'Genel ağ',
    networkProfileWhy: (names: string) =>
        `Windows, «${names}» ağını genel olarak işaretlemiş. Böyle bir ağda Windows kimseyi bilgisayara ulaşamaz.`,

    granted: 'İzin verildi',
    waiting: 'Yanıtınız bekleniyor',
    ask: 'İzin ver',
    open: 'Ayarları aç',
    allowFirewall: 'Güvenlik duvarında izin ver',

    noWindowMac: 'macOS penceresi açılmadı mı, yoksa «İzin Verme»ye mi bastınız? Ayarları açıp DuoWave’i açın.',
    stepsMicrophoneWindows: 'Ayarlar’da «Mikrofon erişimi» ve «Masaüstü uygulamalarının mikrofonunuza erişmesine izin ver» seçeneklerini açın.',
    stepsNetworkWindows: 'Bilgisayarın bağlı olduğu ağı açın ve «Özel ağ»ı seçin.',
    stepsFirewall: 'Windows yönetici izni isteyecek.',
    notHere: 'Düğmeler yalnızca bu bilgisayardaki DuoWave uygulamasında çalışır.',
    failed: 'Olmadı. Yeniden deneyin.',

    pictureCaption: 'macOS penceresi böyle görünür. İçinde «İzin Ver»e basın.',
    promptLocalNetwork: '«DuoWave», yerel ağlardaki cihazları bulabilsin mi?',
    promptLocalNetworkBody: 'Ağ geçidi, Hoparlörü ev ağınızda bulur ve onunla konuşur.',
    promptMicrophone: '«DuoWave» Mikrofona erişmek istiyor.',
    promptMicrophoneBody: 'DuoWave, «Konuş»a veya konuşma tuşuna bastığınızda sizi duyar ve kendi sesiniz için sesinizi kaydeder.',
    promptDeny: 'İzin Verme',
    promptAllow: 'İzin Ver',

    guide: (section: string) => `«${section}» bölümünü açın, DuoWave’i bulun ve anahtarını açın.`,
    guideMicrophone: 'Mikrofon',
    guideLocalNetwork: 'Yerel Ağ',
    guideDone: 'Tamam. Ayarları kapatabilirsiniz.',
    guideClose: 'İpucunu kapat',

    sectionTitle: 'Bu bilgisayardaki izinler',
    sectionAbout: 'Sistemin DuoWave’e vermesi gereken izinler. İşaretler kendi kendine güncellenir.',
    sectionEmpty: 'Bu bilgisayarda izin verilecek bir şey yok.',

    micForComputer: 'Bilgisayar sizi kendisi duyacak. Mikrofona izin verin.',
};

export default tr;

// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const ur: PartialTranslation<typeof ru> = {
    stepTitleMac: 'DuoWave کو دو چیزیں اجازت دیں',
    stepAboutMac:
        'macOS پہلے پوچھتا ہے جب کوئی پروگرام آپ کو سننا چاہے یا آپ کے گھر کے نیٹ ورک پر ڈیوائسیں تلاش کرنا چاہے۔ یہاں ”اجازت دیں“ دبائیں، پھر macOS کی ونڈو میں۔',
    stepTitleWindows: 'Windows کچھ روک رہا ہے',
    stepAboutWindows: 'اس کے بغیر DuoWave اسپیکر نہیں ڈھونڈ سکتا یا آپ کو نہیں سن سکتا۔ ہر قطار کے پاس ایک بٹن ہے جو اسے ٹھیک کر دیتا ہے۔',
    later: 'بعد میں',
    allDone: 'سب کچھ کی اجازت مل گئی۔ آگے بڑھتے ہیں۔',

    localNetwork: 'مقامی نیٹ ورک',
    localNetworkWhy: 'گھر میں اسپیکر اور دوسرے کمپیوٹر تلاش کرنے کے لیے۔',
    microphone: 'مائیکروفون',
    microphoneWhy: 'جب آپ ”بولیں“ یا بات کی کلید دبائیں تو آپ کو سننے کے لیے۔',
    microphoneWhyWindows: 'Windows نے پروگراموں کے لیے مائیکروفون بند کر دیا ہے، اس لیے DuoWave آپ کو نہیں سن سکتا۔',
    notifications: 'اطلاعات',
    notificationsWhy: 'جب کوئی کام مکمل ہو جائے یا Deevi کو آپ کے جواب کی ضرورت ہو تو آپ کو بتانے کے لیے۔',
    accessibility: 'رسائی',
    accessibilityWhy: 'ڈکٹیشن کیا ہوا متن کسی بھی پروگرام میں ڈالنے کے لیے۔',
    screenRecording: 'اسکرین ریکارڈنگ',
    screenRecordingWhy: 'آواز سے اسکرین چلانے کے لیے: DuoWave دیکھتا ہے کہاں کلک کرنا ہے۔',
    firewall: 'فائروال',
    firewallWhy: 'Windows فائروال دوسرے آلات کو اس کمپیوٹر تک پہنچنے نہیں دے رہی: اسپیکر، فون، دوسرا کمپیوٹر۔',
    firewallWhyLinux: 'فائروال (ufw یا firewalld) اسپیکر، فون اور ہب کو اس کمپیوٹر تک پہنچنے اور تلاشے جانے نہیں دیتا۔',
    networkProfile: 'عام نیٹ ورک',
    networkProfileWhy: (names: string) =>
        `Windows نیٹ ورک ”${names}“ کو عام قرار دیتا ہے۔ ایسے نیٹ ورک پر Windows کسی کو کمپیوٹر تک نہیں پہنچنے دیتا۔`,

    granted: 'اجازت ہے',
    waiting: 'آپ کے جواب کا انتظار',
    ask: 'اجازت دیں',
    open: 'ترتیبات کھولیں',
    allowFirewall: 'فائروال میں اجازت دیں',

    noWindowMac: 'macOS کی ونڈو نہیں آئی، یا آپ نے ”اجازت نہ دیں“ دبا دیا؟ ترتیبات کھولیں اور DuoWave آن کریں۔',
    stepsMicrophoneWindows: 'ترتیبات میں ”مائیکروفون تک رسائی“ اور ”ڈیسک ٹاپ ایپس کو مائیکروفون کی اجازت دیں“ آن کریں۔',
    stepsNetworkWindows: 'وہ نیٹ ورک کھولیں جس پر یہ کمپیوٹر جڑا ہے اور ”نجی نیٹ ورک“ چنیں۔',
    stepsFirewall: 'Windows منتظم (ایڈمنسٹریٹر) کی اجازت مانگے گا۔',
    stepsFirewallLinux: 'سسٹم آپ سے پاس ورڈ مانگے گا۔ DuoWave اپنا پورٹ اور ڈیوائسیں تلاش کرنا صرف گھر کے نیٹ ورک کے لیے کھولتا ہے۔',
    notHere: 'یہ بٹن صرف اسی کمپیوٹر پر DuoWave ایپ میں کام کرتے ہیں۔',
    notHere__mac: 'یہ بٹن صرف اسی Mac پر DuoWave ایپ میں کام کرتے ہیں۔',
    failed: 'یہ کام نہیں کیا۔ دوبارہ کوشش کریں۔',

    pictureCaption: 'macOS کی ونڈو ایسی دکھتی ہے۔ اس میں ”اجازت دیں“ دبائیں۔',
    promptLocalNetwork: '”DuoWave“ کو مقامی نیٹ ورک پر ڈیوائسیں تلاش کرنے کی اجازت دیں؟',
    promptLocalNetworkBody: 'گیٹ وے آپ کے گھر کے نیٹ ورک پر اسپیکر تلاش کرتا ہے اور اس سے بات کرتا ہے۔',
    promptMicrophone: '”DuoWave“ مائیکروفون تک رسائی چاہتا ہے۔',
    promptMicrophoneBody: 'جب آپ ”بولیں“ یا بات کی کلید دبائیں تو DuoWave آپ کو سنتا ہے، اور آپ کی اپنی آواز بنانے کے لیے آپ کی آواز ریکارڈ کرتا ہے۔',
    promptDeny: 'اجازت نہ دیں',
    promptAllow: 'اجازت دیں',
    guideIn: 'سسٹم ترتیبات میں کھولیں',
    guideFind: 'DuoWave تلاش کریں اور آن کریں۔',

    guideMicrophone: 'مائیکروفون',
    guideLocalNetwork: 'مقامی نیٹ ورک',
    guideNotifications: 'اطلاعات',
    guideAccessibility: 'رسائی',
    guideScreenRecording: 'اسکرین اور سسٹم آڈیو ریکارڈنگ',
    guideDoneTitle: 'ہو گیا',
    guideDone: 'آپ ترتیبات بند کر سکتے ہیں۔',
    guideClose: 'اشارہ بند کریں',

    sectionTitle: 'اس کمپیوٹر کی اجازتیں',
    sectionTitle__mac: 'اس Mac کی اجازتیں',
    sectionAbout: 'سسٹم کو DuoWave کے لیے کیا اجازت دینا ہے۔ ٹکیں خود بخود اپڈیٹ ہوتی ہیں۔',
    sectionEmpty: 'اس کمپیوٹر پر کسی چیز کی اجازت دینے کی ضرورت نہیں۔',

    micForComputer: 'کمپیوٹر خود آپ کو سنے گا۔ مائیکروفون کی اجازت دیں۔',
};

export default ur;

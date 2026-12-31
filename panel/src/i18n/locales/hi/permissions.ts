// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/permissions.ts (a person who checked it writes «// checked» here).
// Settings → Access, the guide window beside the Mac's System Settings and the drawn macOS windows.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/permissions';

const hi: PartialTranslation<typeof ru> = {
    stepTitleMac: 'DuoWave को दो चीज़ों की इजाज़त दें',
    stepAboutMac:
        'macOS पहले पूछता है, फिर कोई प्रोग्राम आपको सुन या आपके होम नेटवर्क पर डिवाइस ढूंढ सकता है। यहां “इजाज़त दें” दबाएं, फिर macOS की विंडो में।',
    stepTitleWindows: 'Windows कुछ रोक रहा है',
    stepAboutWindows: 'इसके बिना DuoWave स्पीकर नहीं ढूंढ पाएगा या आपको नहीं सुन पाएगा। हर पंक्ति में एक बटन है जो इसे ठीक कर देता है।',
    later: 'बाद में',
    allDone: 'सब कुछ इजाज़त मिल गई है। आगे बढ़ते हैं।',

    localNetwork: 'लोकल नेटवर्क',
    localNetworkWhy: 'घर में स्पीकर और दूसरे कंप्यूटर ढूंढने के लिए।',
    microphone: 'माइक्रोफ़ोन',
    microphoneWhy: 'जब आप “बोलें” या टॉक कुंजी दबाएं, तब आपको सुनने के लिए।',
    microphoneWhyWindows: 'Windows ने प्रोग्राम के लिए माइक्रोफ़ोन बंद कर दिया है, इसलिए DuoWave आपको नहीं सुन पा रहा।',
    notifications: 'नोटिफिकेशन',
    notificationsWhy: 'जब कोई काम पूरा हो या Deevi को आपके जवाब की ज़रूरत हो, तब आपको बताने के लिए।',
    accessibility: 'एक्सेसिबिलिटी',
    accessibilityWhy: 'डिक्टेशन किया हुआ टेक्स्ट किसी भी प्रोग्राम में डालने के लिए।',
    screenRecording: 'स्क्रीन रिकॉर्डिंग',
    screenRecordingWhy: 'आवाज़ से स्क्रीन चलाने के लिए: DuoWave देख पाता है कहां क्लिक करना है।',
    firewall: 'फ़ायरवॉल',
    firewallWhy: 'Windows फ़ायरवॉल दूसरे डिवाइस को इस कंप्यूटर तक नहीं पहुंचने देता: स्पीकर, फ़ोन, दूसरा कंप्यूटर।',
    firewallWhyLinux: 'फ़ायरवॉल (ufw या firewalld) स्पीकर, फ़ोन और हब को इस कंप्यूटर तक नहीं पहुंचने देता और उन्हें ढूंढने से भी रोकता है।',
    networkProfile: 'पब्लिक नेटवर्क',
    networkProfileWhy: (names: string) =>
        `Windows ने “${names}” नेटवर्क को पब्लिक मार्क किया है। ऐसे नेटवर्क पर Windows किसी को कंप्यूटर तक नहीं पहुंचने देता।`,

    granted: 'इजाज़त मिली',
    waiting: 'आपके जवाब का इंतज़ार है',
    ask: 'इजाज़त दें',
    open: 'सेटिंग्स खोलें',
    allowFirewall: 'फ़ायरवॉल में इजाज़त दें',

    noWindowMac: 'macOS की विंडो नहीं आई, या आपने “इजाज़त न दें” दबा दिया? सेटिंग्स खोलें और DuoWave चालू करें।',
    stepsMicrophoneWindows: 'सेटिंग्स में “माइक्रोफ़ोन एक्सेस” और “डेस्कटॉप ऐप को माइक्रोफ़ोन का एक्सेस दें” चालू करें।',
    stepsNetworkWindows: 'जिस नेटवर्क से कंप्यूटर जुड़ा है उसे खोलें और “प्राइवेट नेटवर्क” चुनें।',
    stepsFirewall: 'Windows एडमिनिस्ट्रेटर की इजाज़त मांगेगा।',
    stepsFirewallLinux: 'सिस्टम आपसे पासवर्ड पूछेगा। DuoWave अपना पोर्ट और डिवाइस सर्च सिर्फ़ होम नेटवर्क के लिए खोलेगा।',
    notHere: 'ये बटन सिर्फ़ इस कंप्यूटर पर DuoWave ऐप में काम करते हैं।',
    notHere__mac: 'ये बटन सिर्फ़ इस Mac पर DuoWave ऐप में काम करते हैं।',
    failed: 'काम नहीं बना। फिर से कोशिश करें।',

    pictureCaption: 'macOS की विंडो ऐसी दिखती है। इसमें “इजाज़त दें” दबाएं।',
    promptLocalNetwork: '“DuoWave” को लोकल नेटवर्क पर डिवाइस ढूंढने की इजाज़त दें?',
    promptLocalNetworkBody: 'गेटवे आपके होम नेटवर्क पर स्पीकर ढूंढता है और उससे बात करता है।',
    promptMicrophone: '“DuoWave” माइक्रोफ़ोन का एक्सेस चाहता है।',
    promptMicrophoneBody: 'जब आप “बोलें” या टॉक कुंजी दबाएं, तब DuoWave आपको सुनता है, और आपकी अपनी आवाज़ के लिए आपकी आवाज़ रिकॉर्ड करता है।',
    promptDeny: 'इजाज़त न दें',
    promptAllow: 'इजाज़त दें',
    guideIn: 'सिस्टम सेटिंग्स में खोलें',
    guideFind: 'DuoWave ढूंढें और चालू करें।',

    guideMicrophone: 'माइक्रोफ़ोन',
    guideLocalNetwork: 'लोकल नेटवर्क',
    guideNotifications: 'नोटिफिकेशन',
    guideAccessibility: 'एक्सेसिबिलिटी',
    guideScreenRecording: 'स्क्रीन और सिस्टम ऑडियो रिकॉर्डिंग',
    guideDoneTitle: 'हो गया',
    guideDone: 'अब सेटिंग्स बंद कर सकते हैं।',
    guideClose: 'हिंट बंद करें',

    sectionTitle: 'इस कंप्यूटर की इजाज़तें',
    sectionTitle__mac: 'इस Mac की इजाज़तें',
    sectionAbout: 'सिस्टम को DuoWave के लिए क्या इजाज़त देना है। टिक खुद अपडेट होते हैं।',
    sectionEmpty: 'इस कंप्यूटर पर कुछ भी इजाज़त देने की ज़रूरत नहीं है।',

    micForComputer: 'कंप्यूटर खुद आपको सुनेगा। माइक्रोफ़ोन की इजाज़त दें।',
};

export default hi;

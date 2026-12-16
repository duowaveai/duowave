// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const hi: PartialTranslation<typeof ru> = {
    viewerLabel: 'देखें',
    close: 'बंद करें',
    previous: 'पीछे',
    next: 'आगे',
    counter: (n: number, of: number) => `${n} / ${of}`,
    fullscreen: 'पूरी स्क्रीन',
    share: 'शेयर करें',
    original: 'ओरिजिनल डाउनलोड करें',
    opening: 'खोल रहे हैं…',
    notShown: 'ब्राउज़र यह फ़ाइल नहीं दिखाता, लेकिन आप इसे डाउनलोड कर सकते हैं।',
    notPlayed: 'ब्राउज़र यह फ़ाइल नहीं चलाता, लेकिन आप इसे डाउनलोड कर सकते हैं।',
    failed: 'खोलने में कुछ गड़बड़ हुई',
    noViewer: 'पैनल का व्यूअर यहाँ नहीं है',
    nothing: 'दिखाने के लिए कुछ नहीं है',
    ownPath: 'अपने फ़ोल्डर की फ़ाइल का पाथ चाहिए, जैसे episodes/01.mp4',
    draftNoFolder: 'ड्राफ़्ट का अपना फ़ोल्डर नहीं है',
    model3d: '3D मॉडल',
    model3dHint: 'उंगली या माउस से घुमाएँ, दो उंगलियों या व्हील से ज़ूम करें',
    model3dLoading: 'मॉडल लोड हो रहा है…',
    model3dFailed: 'मॉडल नहीं खुला',
    model3dTooBig: 'मॉडल 20 MB से बड़ा है, इसे यहाँ नहीं घुमाया जा सकता',
    model3dNoGl: 'यहाँ 3D नहीं दिखाया जा सकता',
    model3dFile: 'यह प्रिंटिंग या किसी दूसरे 3D प्रोग्राम की फ़ाइल है, आप इसे डाउनलोड कर सकते हैं।',
};

export default hi;

// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/localAsr.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/localAsr';

const hi: PartialTranslation<typeof ru> = {
    backendMetal: 'Mac का GPU',
    backendVulkan: 'GPU',
    backendCuda: 'NVIDIA GPU',
    backendRocm: 'AMD GPU',
    backendCpu: 'CPU',
    backendThis: 'यह कंप्यूटर',
    backendThis__mac: 'यह Mac',

    downloading: (done: number, total: number) => `मॉडल डाउनलोड हो रहा है · ${total} में से ${done} MB`,
    loadingWhile: (serving: string) => `${serving} के काम करते हुए नया मॉडल लोड हो रहा है`,
    loading: 'मॉडल लोड हो रहा है…',
    readyHere: (where: string, device: string, fallback: string) => `यहाँ चल रहा है, ${where}${device}${fallback} पर`,
    gpuFailed: ', GPU फेल हो गया',
    failedServing: (serving: string) => `${serving} चल रहा है, लेकिन नया मॉडल शुरू नहीं हुआ`,
    failed: 'नहीं चल रहा',
    noModel: 'कोई मॉडल नहीं चुना',

    titleFailed: 'सुनना शुरू नहीं हुआ',
    titleSetup: 'सुनने की तैयारी हो रही है',
    downloadingNote: 'स्पीच रिकग्निशन मॉडल एक बार डाउनलोड होगा। उसके बाद यह इसी कंप्यूटर पर, बिना इंटरनेट के चलेगा।',
    downloadingNote__mac: 'स्पीच रिकग्निशन मॉडल एक बार डाउनलोड होगा। उसके बाद यह इसी Mac पर, बिना इंटरनेट के चलेगा।',
    progressLabel: 'रिकग्निशन मॉडल',
    notStarted: 'रिकग्निशन शुरू नहीं हुआ।',
    listening: (serving: string) => `फ़िलहाल ${serving} सुन रहा है।`,
    retrying: 'कोशिश हो रही है…',
    retry: 'फिर कोशिश करें',
};

export default hi;

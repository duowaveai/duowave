// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'एक' : n} ${plural(n, { one: 'काम', other: 'काम' })}`;

const hi: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} आपका ${waiting === 1 ? 'इंतज़ार है' : 'इंतज़ार हैं'}`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'एक' : running) : things(running)} चल ${running === 1 ? 'रहा है' : 'रहे हैं'}`);
        return parts.length ? `${name}. ${parts.join(', ')}. क्विक सेटिंग्स` : `${name}. क्विक सेटिंग्स`;
    },
    waitingWord: (n: number) => (n === 1 ? 'आपका इंतज़ार है' : 'आपका इंतज़ार हैं'),
    runningWords: (n: number) => `${n} चल रहे हैं`,
    // «Дополнительно» (kit/more.tsx): the fold at the bottom of a page or a window
    fold: 'और विकल्प',
    foldChanged: (n: number) => `बदले गए: ${n}`,
    backTo: (label: string) => `वापस: ${label}`,
    close: 'बंद करें',
    more: 'और',
    page: {
        title: 'किट',
        lead: 'हर हिस्सा कैनवास «एक DuoWave इंटरफ़ेस» के बोर्ड से बनाया गया है। उनसे मिलान करें।',
        buttons: 'बटन',
        dark: 'सेव करें',
        plain: 'रद्द करें',
        outline: 'एडजस्ट करें',
        danger: 'डिस्कनेक्ट करें',
        busy: 'सेव हो रहा है',
        switches: 'स्विच और विकल्प',
        rows: 'पंक्तियाँ',
        rowTitle: 'सुनना',
        rowSub: 'इस कंप्यूटर पर बोली पहचानता है',
        rowSub__mac: 'इस Mac पर बोली पहचानता है',
        works: 'काम कर रहा है',
        toggleTitle: 'कंप्यूटर को जगाए रखें',
        toggleSub: 'आपके न होने पर एजेंट अपने काम पूरे करता है। स्क्रीन बंद हो सकती है।',
        fields: 'फ़ील्ड',
        fieldLabel: 'मैसेज सिग्नेचर',
        search: 'कनेक्शन खोजें',
        cards: 'कार्ड',
        cardTitle: 'Linux 6.18 की ख़बरें',
        cardSub: 'एजेंट सोर्स पढ़ रहा है: 6 में से 4',
        stop: 'रोकें',
        progress: 'सोर्स पढ़े गए',
        board: 'प्रोजेक्ट बोर्ड',
        boardPlan: [
            { text: 'सुबह के डायरेक्ट फ़्लाइट ढूँढ़ें', state: 'done' as const },
            { text: 'समंदर के पास शांत होटल', state: 'working' as const },
            { text: 'पहली शाम के लिए टेबल', state: 'pending' as const },
            { text: 'बुक और पे करें', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'लीना',
        windows: 'विंडो',
        openWindow: 'विंडो खोलें',
        openConfirm: 'पूछें',
        windowTitle: 'Telegram',
        windowAbout: 'कनेक्टेड',
        innerTitle: 'कहाँ लिखें',
        innerOpen: 'विंडो से विंडो खोलें',
        confirmTitle: 'Telegram डिस्कनेक्ट करें?',
        confirmText: 'DuoWave आपको वहाँ मैसेज लिखना और वहाँ से काम लेना बंद कर देगा। आप इसे कभी भी फिर से कनेक्ट कर सकते हैं।',
        chips: ['सामान्य', 'छोटा', 'ज़्यादा डिटेल', 'मज़ाक के साथ', 'सख़्त'],
        segments: ['होम स्क्रीन', 'लिस्ट', 'कैटलॉग'],
        filters: ['सभी', 'होम स्क्रीन पर', 'आपके बनाए'],
        chip: 'विजेट',
    },
};

export default hi;

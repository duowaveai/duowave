// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const hi: PartialTranslation<typeof ru> = {
    closed: 'विंडो बंद हो गई',
    stopped: 'विंडो बहुत बार लिख रही थी, इसलिए उसे रोक दिया गया।',
    failed: (why: string) => `विंडो नहीं खुली। ${why}`,
    fullscreen: 'पूरी स्क्रीन',
    inline: 'पूरी स्क्रीन से बाहर निकलें',
    close: 'विंडो बंद करें',
    frameTitle: (tool: string, server: string) => `विंडो “${tool}”, सर्वर “${server}”`,
    asked: (list: string) => `विंडो को और पते चाहिए: ${list}। आप इन्हें “कनेक्शन” में अनुमति दे सकते हैं।`,
    callTitle: 'विंडो एक टूल चलाना चाहती है',
    callOk: 'चलाएँ',
    messageTitle: 'विंडो बातचीत में लिखना चाहती है',
    messageOk: 'भेजें',
    linkTitle: 'लिंक खोलें?',
    linkText: (server: string, url: string) => `“${server}” की विंडो ${url} खोलती है`,
    linkOk: 'खोलें',
    declined: 'व्यक्ति नहीं माना।',
    appFrameTitle: (title: string) => `विंडो “${title}”`,
    appFailed: (why: string) => `विंडो नहीं खुली: ${why}`,
    appNoResources: 'ऐप की विंडो रिसोर्सेज़ नहीं पढ़ती। डेटा ऐप के फ़ंक्शन से लें।',
    appFileTooBig: 'तस्वीर विंडो के लिए बहुत बड़ी है।',
};

export default hi;

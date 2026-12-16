// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const hi: PartialTranslation<typeof ru> = {
    title: 'अभी',
    view: 'कैसे दिखाएँ',
    desk: 'होम स्क्रीन',
    list: 'सूची',
    loading: 'देख रहा हूँ कि क्या चल रहा है…',
    unavailable: '“अभी” की फ़ीड लोड नहीं हुई।',
    nothing: 'अभी कुछ नहीं चल रहा और आपके लिए कुछ इंतज़ार में नहीं है।',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'काम आपका इंतज़ार' : 'काम आपका इंतज़ार'} कर ${asking === 1 ? 'रहा है' : 'रहे हैं'}, ${going} चल ${going === 1 ? 'रहा है' : 'रहे हैं'}।`
            : going > 0
              ? `${going} ${going === 1 ? 'काम चल रहा है' : 'काम चल रहे हैं'}।`
              : 'अभी कुछ नहीं चल रहा।',
    all: 'पूरी सूची',
    hintsLead: 'कहें, जैसे:',
    toolsHint: 'अपने AI टूल कनेक्ट करें और उनके काम यहाँ दिखेंगे। यह “ऐप” में है, “कनेक्शन” टैब पर।',
    toolsOpen: 'कनेक्ट करें',
};

export default hi;

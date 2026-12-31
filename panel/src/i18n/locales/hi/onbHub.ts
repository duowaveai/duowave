// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/onbHub.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbHub';

const hi: PartialTranslation<typeof ru> = {
    machine: {
        ram: (gb: number) => `${gb} GB RAM`,
        laptop: 'लैपटॉप',
        weak: 'मॉडल खुद चलाने के लिए थोड़ा कमज़ोर',
    },
    speaker: {
        alice: 'एलिस',
        callNote: 'स्पीकर पर हर शब्द 8–14 MB RAM लेता है।',
    },
    mind: {
        why: {
            parakeet: '25 यूरोपीय भाषाएँ समझता है और इस कंप्यूटर पर तेज़ चलता है',
            parakeet__mac: '25 यूरोपीय भाषाएँ समझता है और इस Mac पर तेज़ चलता है',
            whisperTurbo: 'लगभग हर भाषा समझता है और इस कंप्यूटर पर अच्छा चलता है',
            whisperTurbo__mac: 'लगभग हर भाषा समझता है और इस Mac पर अच्छा चलता है',
            gigaam: 'रूसी सबसे अच्छा समझता है और RAM बचाता है',
            whisperSmall: 'हल्का: कमज़ोर कंप्यूटर पर बोझ नहीं डालता',
            whisperSmall__mac: 'हल्का: कमज़ोर Mac पर बोझ नहीं डालता',
            piper: 'स्वाभाविक लगता है और प्रोसेसर पर चलता है',
            alba: 'इस भाषा की अपनी आवाज़ अभी नहीं है, अंग्रेज़ी वाली बोलती है',
        },
    },
    agentStep: {
        loadMb: (done: string, total: string) => `${total} में से ${done} MB`,
    },
    more: {
        phoneTitle: 'फ़ोन',
        phoneLead: 'फ़ोन से पैनल और बात। कैमरा कोड पर घुमाएँ।',
        phoneQr: 'कोड दिखाएँ',
        phoneNext: 'फ़ोन के लिए कोड',
        speakerTitle: 'स्पीकर',
        speakerLead: 'Yandex Station कमरे में सुनता और जवाब देता है।',
        speakerMac: 'Mac लोकल नेटवर्क की अनुमति माँगेगा: इसी से DuoWave स्पीकर ढूँढता है।',
        speakerRoot: 'स्पीकर में root और SSH होना चाहिए।',
        speakerGuide: 'root कैसे लें',
        speakerOpen: 'स्पीकर ढूँढें',
        speakerNext: 'स्पीकर की खोज',
        speakerDone: 'कनेक्टेड',
        turboLead: 'मिनी-PC, Mac mini या कोई दूसरा कंप्यूटर भारी काम संभालता है: आवाज़, मॉडल और एजेंट।',
        turboOpen: 'Turbo जोड़ें',
        turboWait: 'इसका 6 अंकों का कोड यहाँ दिखेगा। इंतज़ार है कि कंप्यूटर कनेक्शन माँगे।',
        turboJoined: (name: string) => (name ? `\u2018${name}\u2019 कनेक्ट है` : 'Turbo कनेक्ट है'),
        turboNext: 'दूसरा कंप्यूटर',
        wordDownloads: (size: string) => `${size} डाउनलोड होगा`,
        deviceTitle: 'DuoWave डिवाइस',
        deviceLead: 'गोल फ़ोब, स्क्रीन के साथ: इस पर Deevi रहता है, सुनता और जवाब देता है। और भी घड़ियाँ, ईयरबड और हर चीज़ जिसमें माइक्रोफ़ोन है।',
        soon: 'जल्द आ रहा है',
        again: 'खोलें',
        done: 'हो गया',
    },
    done: {
        dictationOff: 'बंद',
        notChosen: 'नहीं चुना',
    },
};

export default hi;

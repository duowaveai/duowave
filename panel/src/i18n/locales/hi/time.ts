// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/time.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/time';

const words: PartialTranslation<typeof ru> = {
    picture: 'घर का दिन, उस पर शांत समय',
    night: 'शांत',
    day: 'DuoWave पहले बोल सकता है',
    dayAll: 'कोई शांत समय नहीं',
    fromChip: 'कब से',
    toChip: 'कब तक',
    fromLabel: 'शांत समय की शुरुआत',
    toLabel: 'शांत समय का अंत',
    now: (time: string) => `अभी ${time}`,
    dnd: 'परेशान न करें',
    dndOn: (at: string) => `${at} तक शांति: DuoWave, एजेंट और ऐप सिर्फ़ जवाब देते हैं। ख़बरें रुकेंगी।`,
    dndOff: 'जब अभी शांति चाहिए, तब चालू करें। 12 घंटे बाद अपने आप बंद हो जाएगा।',
    quiet: 'शांत समय',
    quietAbout: 'इस समय DuoWave, एजेंट और ऐप सिर्फ़ जवाब देते हैं, खुद पहले कभी नहीं बोलते। खबरें सुबह तक इंतज़ार करेंगी।',
    quietOff: 'बंद: DuoWave, एजेंट और ऐप कभी भी बोल सकते हैं।',
    when: 'कब शांत रहे',
    until: 'तक',
    zone: 'टाइम ज़ोन',
    zoneAbout: 'शांत समय, शेड्यूल, रात का काम और जवाबों में बताया गया समय इसी के हिसाब से चलते हैं।',
    zoneOwn: 'इस कंप्यूटर जैसा',
    zoneOwn__mac: 'इस Mac जैसा',
    zoneOwnStation: 'स्पीकर जैसा',
    zoneNone: 'चुना नहीं गया',
    zoneNoneAbout: 'इस कंप्यूटर ने अपना टाइम ज़ोन नहीं बताया। चुनें कि आप कहाँ रहते हैं।',
    zoneNoneAbout__mac: 'इस Mac ने अपना टाइम ज़ोन नहीं बताया। चुनें कि आप कहाँ रहते हैं।',
    zonePick: 'टाइम ज़ोन चुनें',
    zoneSearch: 'शहर या देश',
    zoneNotFound: 'कुछ नहीं मिला। कोई देश या बड़ा शहर आज़माएँ।',
    zoneMore: (n: number) => `पहले ${n} दिखाए गए हैं। खोज को और सटीक करें।`,
    nightWork: 'रात का काम',
    nightAbout: 'आपके सोते समय Deevi अपनी मेमोरी और सबक सँभालता है।',
    schedule: 'शेड्यूल',
    toTime: 'शांत समय और शेड्यूल',
    toTimeSub: 'एजेंट कब चुप रहता है, उसकी निगरानी, रिमाइंडर और समय पर होने वाले काम',
};

export default words;

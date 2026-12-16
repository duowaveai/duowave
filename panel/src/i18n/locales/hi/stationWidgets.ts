// Hindi: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const hi: PartialTranslation<typeof ru> = {
    reading: 'पढ़ रहे हैं…',
    copyFrom: (when: string) => `${when} की कॉपी`,
    noTimersCopy: (copy: string) => `कोई टाइमर नहीं था (${copy})।`,
    noTimers: 'कोई टाइमर नहीं। स्पीकर से कहें: “चाय के लिए पाँच मिनट का टाइमर लगाओ”।',
    copyOffline: (copy: string) => `${copy} — स्पीकर ऑफ़लाइन है`,
    timer: 'टाइमर',
    paused: ' · रुका हुआ',
    onComputer: ' · कंप्यूटर पर',
    elapsed: (percent: number) => `${percent} प्रतिशत बीत चुका`,
    justNow: 'अभी-अभी',
    minutes: (n: number) => `${n} मिनट`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} घं ${minutes} मिनट`,
    music: 'म्यूज़िक',
    nothingPlayedCopy: (copy: string) => `कुछ नहीं बज रहा था (${copy})।`,
    nothingPlaying: 'अभी कुछ नहीं बज रहा। कहें: “रेडियो चलाओ” या “कोई म्यूज़िक बजाओ”।',
    musicLabel: (playing: boolean, title: string) => `म्यूज़िक: “${title}” ${playing ? 'बज रही है' : 'रुकी है'}`,
    playingOnSpeaker: 'स्पीकर पर बज रहा है',
    onPause: 'पॉज़ पर',
    stopped: 'बंद है',
    like: 'पसंद',
    onAir: (time: string) => `${time} से चल रहा है`,
    yandexPlays: 'स्पीकर बजा रहा है',
    appPlays: 'एक ऐप बजा रहा है — बटन उसी को कंट्रोल करते हैं',
    playingFor: (time: string) => `${time} से बज रहा है`,
    saidToAlice: (words: string) => `स्पीकर से कहा: “${words}”`,
    onAirNow: 'चल रहा है',
    listened: (done: string, total: string) => `${total} में से ${done} चल चुका`,
    previous: 'पिछला',
    next: 'अगला',
    stop: 'बंद करें',
    pause: 'पॉज़',
    play: 'चलाएँ',
};

export default hi;

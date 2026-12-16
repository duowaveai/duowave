// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const tl: PartialTranslation<typeof ru> = {
    reading: 'Binabasa…',
    copyFrom: (when: string) => `kopya mula noong ${when}`,
    noTimersCopy: (copy: string) => `Walang mga timer (${copy}).`,
    noTimers: 'Walang mga timer. Sabihin sa Speaker: “mag-set ng timer sa limang minuto”.',
    copyOffline: (copy: string) => `${copy} — offline ang Speaker`,
    timer: 'Timer',
    paused: ' · naka-pause',
    onComputer: ' · sa computer',
    elapsed: (percent: number) => `${percent} porsyento ang lumipas`,
    justNow: 'kanina lang',
    minutes: (n: number) => `${n} min`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} oras ${minutes} min`,
    music: 'Musika',
    nothingPlayedCopy: (copy: string) => `Walang tumugtog (${copy}).`,
    nothingPlaying: 'Walang tumutugtog ngayon. Sabihin: “i-play ang radyo” o “i-play ang musika”.',
    musicLabel: (playing: boolean, title: string) => `Musika: “${title}” ${playing ? 'tumutugtog' : 'nahinto'}`,
    playingOnSpeaker: 'tumutugtog sa Speaker',
    onPause: 'naka-pause',
    stopped: 'hinto',
    like: 'Like',
    onAir: (time: string) => `on air sa loob ng ${time}`,
    yandexPlays: 'Tumutugtog ang Speaker',
    appPlays: 'may App na tumutugtog — kumokontrol ang mga button dito',
    playingFor: (time: string) => `tumutugtog sa loob ng ${time}`,
    saidToAlice: (words: string) => `Sinabi sa Speaker: “${words}”`,
    onAirNow: 'on air',
    listened: (done: string, total: string) => `Napakinggan ${done} sa ${total}`,
    previous: 'Nauna',
    next: 'Susunod',
    stop: 'I-stop',
    pause: 'I-pause',
    play: 'I-play',
};

export default tl;

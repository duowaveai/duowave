// Indonesian: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const id: PartialTranslation<typeof ru> = {
    reading: 'Membaca…',
    copyFrom: (when: string) => `salinan dari ${when}`,
    noTimersCopy: (copy: string) => `Tidak ada timer (${copy}).`,
    noTimers: 'Tidak ada timer. Katakan ke speaker: “pasang timer teh selama lima menit”.',
    copyOffline: (copy: string) => `${copy} — speaker sedang offline`,
    timer: 'Timer',
    paused: ' · dijeda',
    onComputer: ' · di komputer',
    elapsed: (percent: number) => `${percent} persen berlalu`,
    justNow: 'baru saja',
    minutes: (n: number) => `${n} mnt`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} jam ${minutes} mnt`,
    music: 'Musik',
    nothingPlayedCopy: (copy: string) => `Tidak ada yang diputar (${copy}).`,
    nothingPlaying: 'Sedang tidak ada yang diputar. Katakan: “putar radio” atau “putar musik”.',
    musicLabel: (playing: boolean, title: string) => `Musik: “${title}” ${playing ? 'sedang diputar' : 'dihentikan'}`,
    playingOnSpeaker: 'diputar di speaker',
    onPause: 'dijeda',
    stopped: 'dihentikan',
    like: 'Suka',
    onAir: (time: string) => `tayang selama ${time}`,
    yandexPlays: 'Speaker sedang memutar',
    appPlays: 'sebuah aplikasi sedang memutar — tombol mengendalikannya',
    playingFor: (time: string) => `diputar ${time}`,
    saidToAlice: (words: string) => `Dikatakan ke speaker: “${words}”`,
    onAirNow: 'tayang',
    listened: (done: string, total: string) => `Diputar ${done} dari ${total}`,
    previous: 'Sebelumnya',
    next: 'Berikutnya',
    stop: 'Berhenti',
    pause: 'Jeda',
    play: 'Putar',
};

export default id;

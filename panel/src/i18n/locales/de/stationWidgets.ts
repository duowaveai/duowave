// German: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const de: PartialTranslation<typeof ru> = {
    reading: 'Wird gelesen…',
    copyFrom: (when: string) => `Kopie vom ${when}`,
    noTimersCopy: (copy: string) => `Es gab keine Timer (${copy}).`,
    noTimers: 'Keine Timer. Sagen Sie dem Lautsprecher: „stell einen Tee-Timer auf fünf Minuten“.',
    copyOffline: (copy: string) => `${copy} — der Lautsprecher ist offline`,
    timer: 'Timer',
    paused: ' · pausiert',
    onComputer: ' · auf dem Computer',
    elapsed: (percent: number) => `${percent} Prozent vergangen`,
    justNow: 'gerade eben',
    minutes: (n: number) => `${n} Min.`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} Std. ${minutes} Min.`,
    music: 'Musik',
    nothingPlayedCopy: (copy: string) => `Es lief nichts (${copy}).`,
    nothingPlaying: 'Gerade läuft nichts. Sagen Sie: „spiel das Radio“ oder „spiel Musik“.',
    musicLabel: (playing: boolean, title: string) => `Musik: „${title}“ ${playing ? 'läuft' : 'ist gestoppt'}`,
    playingOnSpeaker: 'läuft auf dem Lautsprecher',
    onPause: 'pausiert',
    stopped: 'gestoppt',
    like: 'Gefällt mir',
    onAir: (time: string) => `seit ${time} auf Sendung`,
    yandexPlays: 'Der Lautsprecher spielt',
    appPlays: 'eine App spielt — die Tasten steuern sie',
    playingFor: (time: string) => `spielt seit ${time}`,
    saidToAlice: (words: string) => `Dem Lautsprecher gesagt: „${words}“`,
    onAirNow: 'auf Sendung',
    listened: (done: string, total: string) => `${done} von ${total} gespielt`,
    previous: 'Zurück',
    next: 'Weiter',
    stop: 'Stopp',
    pause: 'Pause',
    play: 'Wiedergabe',
};

export default de;

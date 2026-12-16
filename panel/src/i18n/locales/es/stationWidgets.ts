// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const es: PartialTranslation<typeof ru> = {
    reading: 'Leyendo…',
    copyFrom: (when: string) => `copia de ${when}`,
    noTimersCopy: (copy: string) => `No había temporizadores (${copy}).`,
    noTimers: 'No hay temporizadores. Dile al altavoz: «pon un temporizador de cinco minutos para el té».',
    copyOffline: (copy: string) => `${copy} — el altavoz está sin conexión`,
    timer: 'Temporizador',
    paused: ' · en pausa',
    onComputer: ' · en la computadora',
    elapsed: (percent: number) => `${percent} por ciento transcurrido`,
    justNow: 'hace un momento',
    minutes: (n: number) => `${n} min`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} h ${minutes} min`,
    music: 'Música',
    nothingPlayedCopy: (copy: string) => `No sonaba nada (${copy}).`,
    nothingPlaying: 'Ahora no suena nada. Di: «pon la radio» o «pon música».',
    musicLabel: (playing: boolean, title: string) => `Música: «${title}» ${playing ? 'está sonando' : 'está detenida'}`,
    playingOnSpeaker: 'sonando en el altavoz',
    onPause: 'en pausa',
    stopped: 'detenida',
    like: 'Me gusta',
    onAir: (time: string) => `al aire durante ${time}`,
    yandexPlays: 'El altavoz está reproduciendo',
    appPlays: 'una app está reproduciendo — los botones la controlan',
    playingFor: (time: string) => `reproduciendo desde hace ${time}`,
    saidToAlice: (words: string) => `Dicho al altavoz: «${words}»`,
    onAirNow: 'al aire',
    listened: (done: string, total: string) => `Reproducido ${done} de ${total}`,
    previous: 'Anterior',
    next: 'Siguiente',
    stop: 'Detener',
    pause: 'Pausa',
    play: 'Reproducir',
};

export default es;

// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const pt: PartialTranslation<typeof ru> = {
    reading: 'Lendo…',
    copyFrom: (when: string) => `cópia de ${when}`,
    noTimersCopy: (copy: string) => `Não havia timers (${copy}).`,
    noTimers: 'Nenhum timer. Diga ao alto-falante: “crie um timer de chá de cinco minutos”.',
    copyOffline: (copy: string) => `${copy} — o alto-falante está offline`,
    timer: 'Timer',
    paused: ' · pausado',
    onComputer: ' · no computador',
    elapsed: (percent: number) => `${percent} por cento decorrido`,
    justNow: 'agora mesmo',
    minutes: (n: number) => `${n} min`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} h ${minutes} min`,
    music: 'Música',
    nothingPlayedCopy: (copy: string) => `Nada estava tocando (${copy}).`,
    nothingPlaying: 'Nada está tocando agora. Diga: “toque o rádio” ou “toque uma música”.',
    musicLabel: (playing: boolean, title: string) => `Música: “${title}” ${playing ? 'tocando' : 'parada'}`,
    playingOnSpeaker: 'tocando no alto-falante',
    onPause: 'pausado',
    stopped: 'parado',
    like: 'Curtir',
    onAir: (time: string) => `no ar há ${time}`,
    yandexPlays: 'O alto-falante está tocando',
    appPlays: 'um app está tocando — os botões o controlam',
    playingFor: (time: string) => `tocando há ${time}`,
    saidToAlice: (words: string) => `Disse ao alto-falante: “${words}”`,
    onAirNow: 'no ar',
    listened: (done: string, total: string) => `Tocado ${done} de ${total}`,
    previous: 'Anterior',
    next: 'Próxima',
    stop: 'Parar',
    pause: 'Pausar',
    play: 'Tocar',
};

export default pt;

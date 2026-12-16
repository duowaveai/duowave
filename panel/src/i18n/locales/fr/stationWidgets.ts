// French: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const fr: PartialTranslation<typeof ru> = {
    reading: 'Lecture…',
    copyFrom: (when: string) => `copie du ${when}`,
    noTimersCopy: (copy: string) => `Aucun minuteur (copie du ${copy}).`,
    noTimers: 'Aucun minuteur. Dites à l’enceinte : « mets un minuteur pour le thé de cinq minutes ».',
    copyOffline: (copy: string) => `${copy} — l’enceinte est hors ligne`,
    timer: 'Minuteur',
    paused: ' · en pause',
    onComputer: ' · sur l’ordinateur',
    elapsed: (percent: number) => `${percent} pour cent écoulés`,
    justNow: 'à l’instant',
    minutes: (n: number) => `${n} min`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} h ${minutes} min`,
    music: 'Musique',
    nothingPlayedCopy: (copy: string) => `Rien ne jouait (${copy}).`,
    nothingPlaying: 'Rien ne joue pour le moment. Dites : « mets la radio » ou « mets de la musique ».',
    musicLabel: (playing: boolean, title: string) => `Musique : « ${title} » ${playing ? 'joue' : 'est arrêtée'}`,
    playingOnSpeaker: 'joue sur l’enceinte',
    onPause: 'en pause',
    stopped: 'arrêtée',
    like: 'J’aime',
    onAir: (time: string) => `à l’antenne depuis ${time}`,
    yandexPlays: 'L’enceinte joue',
    appPlays: 'une application joue — les boutons la contrôlent',
    playingFor: (time: string) => `joue depuis ${time}`,
    saidToAlice: (words: string) => `Dit à l’enceinte : « ${words} »`,
    onAirNow: 'à l’antenne',
    listened: (done: string, total: string) => `Écouté ${done} sur ${total}`,
    previous: 'Précédent',
    next: 'Suivant',
    stop: 'Arrêter',
    pause: 'Pause',
    play: 'Lire',
};

export default fr;

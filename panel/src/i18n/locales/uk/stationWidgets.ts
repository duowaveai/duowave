// Ukrainian: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const uk: PartialTranslation<typeof ru> = {
    reading: 'Читаю…',
    copyFrom: (when: string) => `копія від ${when}`,
    noTimersCopy: (copy: string) => `Таймерів не було (${copy}).`,
    noTimers: 'Таймерів немає. Скажіть колонці: «постав таймер на чай на п’ять хвилин».',
    copyOffline: (copy: string) => `${copy} — колонки немає на зв’язку`,
    timer: 'Таймер',
    paused: ' · на паузі',
    onComputer: ' · на комп’ютері',
    elapsed: (percent: number) => `Минуло ${percent} відсотків`,
    justNow: 'щойно',
    minutes: (n: number) => `${n} хв`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} год ${minutes} хв`,
    music: 'Музика',
    nothingPlayedCopy: (copy: string) => `Нічого не грало (${copy}).`,
    nothingPlaying: 'Зараз нічого не грає. Скажіть: «увімкни радіо» або «увімкни музику».',
    musicLabel: (playing: boolean, title: string) => `Музика: ${playing ? 'грає' : 'зупинена'} «${title}»`,
    playingOnSpeaker: 'грає на колонці',
    onPause: 'на паузі',
    stopped: 'зупинено',
    like: 'Подобається',
    onAir: (time: string) => `в ефірі ${time}`,
    yandexPlays: 'Грає Яндекс',
    appPlays: 'грає додаток — кнопки керують ним',
    playingFor: (time: string) => `грає ${time}`,
    saidToAlice: (words: string) => `Сказала Алісі: «${words}»`,
    onAirNow: 'в ефірі',
    listened: (done: string, total: string) => `Прослухано ${done} з ${total}`,
    previous: 'Назад',
    next: 'Далі',
    stop: 'Зупинити',
    pause: 'Пауза',
    play: 'Грати',
};

export default uk;

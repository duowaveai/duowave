// Turkish: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const tr: PartialTranslation<typeof ru> = {
    reading: 'Okunuyor…',
    copyFrom: (when: string) => `${when} tarihli kopya`,
    noTimersCopy: (copy: string) => `Zamanlayıcı yoktu (${copy}).`,
    noTimers: 'Zamanlayıcı yok. Hoparlöre söyleyin: "beş dakikalık çay zamanlayıcısı kur".',
    copyOffline: (copy: string) => `${copy} — Hoparlör çevrimdışı`,
    timer: 'Zamanlayıcı',
    paused: ' · duraklatıldı',
    onComputer: ' · bilgisayarda',
    elapsed: (percent: number) => `%${percent} geçti`,
    justNow: 'az önce',
    minutes: (n: number) => `${n} dk`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} sa ${minutes} dk`,
    music: 'Müzik',
    nothingPlayedCopy: (copy: string) => `Hiçbir şey çalmıyordu (${copy}).`,
    nothingPlaying: 'Şu anda hiçbir şey çalmıyor. Söyleyin: "radyoyu aç" veya "müzik çal".',
    musicLabel: (playing: boolean, title: string) => `Müzik: "${title}" ${playing ? 'çalıyor' : 'durduruldu'}`,
    playingOnSpeaker: 'Hoparlörde çalıyor',
    onPause: 'duraklatıldı',
    stopped: 'durduruldu',
    like: 'Beğen',
    onAir: (time: string) => `${time}'dir yayında`,
    yandexPlays: 'Hoparlör çalıyor',
    appPlays: 'bir uygulama çalıyor — düğmeler onu yönetir',
    playingFor: (time: string) => `${time}'dir çalıyor`,
    saidToAlice: (words: string) => `Hoparlöre söylendi: "${words}"`,
    onAirNow: 'yayında',
    listened: (done: string, total: string) => `${total} içinden ${done} çalındı`,
    previous: 'Önceki',
    next: 'Sonraki',
    stop: 'Durdur',
    pause: 'Duraklat',
    play: 'Çal',
};

export default tr;

// Urdu: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const ur: PartialTranslation<typeof ru> = {
    reading: 'پڑھ رہا ہے…',
    copyFrom: (when: string) => `${when} کی کاپی`,
    noTimersCopy: (copy: string) => `کوئی ٹائمر نہیں تھا (${copy})۔`,
    noTimers: 'کوئی ٹائمر نہیں۔ اسپیکر سے کہیں: ”چائے کا ٹائمر پانچ منٹ کا لگا دو“۔',
    copyOffline: (copy: string) => `${copy} — اسپیکر آف لائن ہے`,
    timer: 'ٹائمر',
    paused: ' · روکا ہوا',
    onComputer: ' · کمپیوٹر پر',
    elapsed: (percent: number) => `${percent} فیصد گزر گیا`,
    justNow: 'ابھی',
    minutes: (n: number) => `${n} منٹ`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} گھنٹے ${minutes} منٹ`,
    music: 'موسیقی',
    nothingPlayedCopy: (copy: string) => `کچھ نہیں بج رہا تھا (${copy})۔`,
    nothingPlaying: 'ابھی کچھ نہیں بج رہا۔ کہیں: ”ریڈیو چلا دو“ یا ”تھوڑی موسیقی چلا دو“۔',
    musicLabel: (playing: boolean, title: string) => `موسیقی: ”${title}“ ${playing ? 'بج رہی ہے' : 'روک دی گئی ہے'}`,
    playingOnSpeaker: 'اسپیکر پر بج رہا ہے',
    onPause: 'روکا ہوا',
    stopped: 'روک دیا گیا',
    like: 'پسند کریں',
    onAir: (time: string) => `${time} سے آن ایر ہے`,
    yandexPlays: 'اسپیکر بجا رہا ہے',
    appPlays: 'ایک ایپ بجا رہی ہے — بٹن اسی کو کنٹرول کرتے ہیں',
    playingFor: (time: string) => `${time} سے بج رہا ہے`,
    saidToAlice: (words: string) => `اسپیکر سے کہا: ”${words}“`,
    onAirNow: 'آن ایر',
    listened: (done: string, total: string) => `${total} میں سے ${done} چلایا گیا`,
    previous: 'پچھلا',
    next: 'اگلا',
    stop: 'روکیں',
    pause: 'توقف',
    play: 'چلائیں',
};

export default ur;

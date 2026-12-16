// Bengali: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const bn: PartialTranslation<typeof ru> = {
    reading: 'পড়া হচ্ছে…',
    copyFrom: (when: string) => `${when} থেকে কপি`,
    noTimersCopy: (copy: string) => `কোনো টাইমার ছিল না (${copy})।`,
    noTimers: 'কোনো টাইমার নেই। স্পিকারকে বলুন: “চা-এর জন্য পাঁচ মিনিটের টাইমার দাও”。',
    copyOffline: (copy: string) => `${copy} — স্পিকার অফলাইনে আছে`,
    timer: 'টাইমার',
    paused: ' · বিরতিতে',
    onComputer: ' · কম্পিউটারে',
    elapsed: (percent: number) => `${percent} শতাংশ চলে গেছে`,
    justNow: 'এইমাত্র',
    minutes: (n: number) => `${n} মিনিট`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} ঘণ্টা ${minutes} মিনিট`,
    music: 'মিউজিক',
    nothingPlayedCopy: (copy: string) => `কিছুই বাজছিল না (${copy})।`,
    nothingPlaying: 'এখন কিছুই বাজছে না। বলুন: “রেডিও চালাও” বা “কিছু মিউজিক বাজাও”。',
    musicLabel: (playing: boolean, title: string) => `মিউজিক: “${title}” ${playing ? 'বাজছে' : 'থেমে আছে'}`,
    playingOnSpeaker: 'স্পিকারে বাজছে',
    onPause: 'বিরতিতে',
    stopped: 'থেমে আছে',
    like: 'পছন্দ',
    onAir: (time: string) => `${time} ধরে চলছে`,
    yandexPlays: 'স্পিকারে বাজছে',
    appPlays: 'একটি অ্যাপ বাজাচ্ছে — বোতামগুলো সেটাই নিয়ন্ত্রণ করে',
    playingFor: (time: string) => `${time} ধরে বাজছে`,
    saidToAlice: (words: string) => `স্পিকারকে বলা হলো: “${words}”`,
    onAirNow: 'চলছে',
    listened: (done: string, total: string) => `${total} এর মধ্যে ${done} বাজানো হয়েছে`,
    previous: 'আগেরটি',
    next: 'পরেরটি',
    stop: 'থামান',
    pause: 'বিরতি',
    play: 'চালান',
};

export default bn;

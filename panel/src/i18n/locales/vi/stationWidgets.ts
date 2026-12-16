// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/stationWidgets.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/stationWidgets';

const vi: PartialTranslation<typeof ru> = {
    reading: 'Đang đọc…',
    copyFrom: (when: string) => `bản sao từ ${when}`,
    noTimersCopy: (copy: string) => `Không có hẹn giờ nào (${copy}).`,
    noTimers: 'Không có hẹn giờ. Hãy nói với Loa: “hẹn giờ pha trà năm phút”.',
    copyOffline: (copy: string) => `${copy} — Loa đang ngoại tuyến`,
    timer: 'Hẹn giờ',
    paused: ' · tạm dừng',
    onComputer: ' · trên máy tính',
    elapsed: (percent: number) => `Đã qua ${percent} phần trăm`,
    justNow: 'vừa xong',
    minutes: (n: number) => `${n} phút`,
    hoursMinutes: (hours: number, minutes: number) => `${hours} giờ ${minutes} phút`,
    music: 'Nhạc',
    nothingPlayedCopy: (copy: string) => `Không có gì phát (${copy}).`,
    nothingPlaying: 'Hiện không phát gì cả. Hãy nói: “mở radio” hoặc “phát nhạc”.',
    musicLabel: (playing: boolean, title: string) => `Nhạc: “${title}” ${playing ? 'đang phát' : 'đã dừng'}`,
    playingOnSpeaker: 'đang phát trên Loa',
    onPause: 'tạm dừng',
    stopped: 'đã dừng',
    like: 'Thích',
    onAir: (time: string) => `đang phát ${time}`,
    yandexPlays: 'Loa đang phát',
    appPlays: 'một ứng dụng đang phát — các nút điều khiển nó',
    playingFor: (time: string) => `đã phát ${time}`,
    saidToAlice: (words: string) => `Đã nói với Loa: “${words}”`,
    onAirNow: 'đang phát',
    listened: (done: string, total: string) => `Đã phát ${done} trong ${total}`,
    previous: 'Trước',
    next: 'Tiếp',
    stop: 'Dừng',
    pause: 'Tạm dừng',
    play: 'Phát',
};

export default vi;

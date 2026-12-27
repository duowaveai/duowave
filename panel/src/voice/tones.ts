// The talk's two sounds (docs/plans/audio-interface-2.md, «К4. Сигналы»): «слушаю» when the microphone opens, by the
// button or by itself after our question; «услышала» when the thought ended and went to be answered. Both are Handy's
// marimba as made, the same as the gateway's (crates/duowave-ears/src/channel/mouth.rs `tones`), the owner's pick of
// 06.12; the dictation has it a fourth higher. A call (voice/call.ts) has sounds of its own (docs/plans/call-sounds.md;
// owner, 26.12): a start, an end, and two soft marks in it — the person has finished, the person may speak — with a
// switch and a volume apart. Here a small MP3 copy of the files (voice/sounds/), so the panel the
// station carries grows by kilobytes only. Everything else is said in words. The switch and the volume: «Настройки» →
// «Голос и слух» → «Звуки разговора», kept in this browser, on and at full volume by default.

import { routeContext } from './devices';
import callEndFile from './sounds/call_end.mp3?url';
import markHeardFile from './sounds/call_heard.mp3?url';
import callStartFile from './sounds/call_start.mp3?url';
import markYoursFile from './sounds/call_yours.mp3?url';
import heardFile from './sounds/marimba_stop.mp3?url';
import listenFile from './sounds/marimba_start.mp3?url';

/**
 * How long after «слушаю» the panel does not take sound for speech (the microphone hears it): the marimba's strike and
 * the loud part of its ring, as the gateway's `tones::QUIET_MS`. Its quiet tail is the room's noise.
 */
export const LISTEN_TONE_MS = 300;

const KEY = 'duowave.micSounds';
const VOLUME_KEY = 'duowave.micSoundsVolume';
const MARKS_KEY = 'duowave.callMarks';
const MARKS_VOLUME_KEY = 'duowave.callMarksVolume';

/** A call's marks: `markHeard` — the person has finished, `markYours` — the person may speak. */
type Mark = 'markHeard' | 'markYours';
type Tone = 'listen' | 'heard' | 'callStart' | 'callEnd' | Mark;

const FILES: Record<Tone, string> = {
    listen: listenFile,
    heard: heardFile,
    callStart: callStartFile,
    callEnd: callEndFile,
    markHeard: markHeardFile,
    markYours: markYoursFile,
};

const isMark = (tone: Tone): tone is Mark => tone === 'markHeard' || tone === 'markYours';

let context: AudioContext | null = null;
/** The sounds decoded once for the context. */
const decoded = new Map<Tone, Promise<AudioBuffer | null>>();

function switchOf(key: string): boolean {
    try {
        return localStorage.getItem(key) !== 'off';
    } catch {
        return true;
    }
}

function volumeOf(key: string): number {
    try {
        const saved = localStorage.getItem(key);
        const volume = saved === null ? 100 : Number(saved);
        return Number.isFinite(volume) ? Math.min(100, Math.max(0, Math.round(volume))) : 100;
    } catch {
        return 100;
    }
}

function keep(key: string, value: string): void {
    try {
        localStorage.setItem(key, value);
    } catch {
        // Storage closed: as by default.
    }
}

const percent = (volume: number): string => String(Math.min(100, Math.max(0, Math.round(volume))));

/** Whether the talk's sounds play. */
export const micSounds = (): boolean => switchOf(KEY);

/** Turn the talk's sounds on or off. */
export const setMicSounds = (on: boolean): void => keep(KEY, on ? 'on' : 'off');

/** How loud the talk's sounds play, in percent of the sounds as made. */
export const micSoundsVolume = (): number => volumeOf(VOLUME_KEY);

/** Set the talk's sounds' volume, in percent. */
export const setMicSoundsVolume = (volume: number): void => keep(VOLUME_KEY, percent(volume));

/** Whether a call's turns are marked with a soft sound. */
export const callMarks = (): boolean => switchOf(MARKS_KEY);

/** Turn a call's marks on or off. */
export const setCallMarks = (on: boolean): void => keep(MARKS_KEY, on ? 'on' : 'off');

/** How loud a call's marks play, in percent of the marks as made. */
export const callMarksVolume = (): number => volumeOf(MARKS_VOLUME_KEY);

/** Set the marks' volume, in percent. */
export const setCallMarksVolume = (volume: number): void => keep(MARKS_VOLUME_KEY, percent(volume));

/** The sound's output changed: the sounds go there too. */
export function rerouteTones(): void {
    if (context) routeContext(context);
}

/** The sound of `tone`, fetched and decoded once; null if the browser could not. */
function sound(context: AudioContext, tone: Tone): Promise<AudioBuffer | null> {
    let ready = decoded.get(tone);
    if (!ready) {
        ready = fetch(FILES[tone])
            .then((response) => response.arrayBuffer())
            .then((bytes) => context.decodeAudioData(bytes))
            .catch(() => null);
        decoded.set(tone, ready);
    }
    return ready;
}

/** Play a sound if its kind is on. If it cannot (the browser gave no sound), nothing is said. */
export function playTone(tone: Tone): void {
    const volume = isMark(tone) ? callMarksVolume() : micSoundsVolume();
    if (!(isMark(tone) ? callMarks() : micSounds()) || volume <= 0) return;
    try {
        if (!context) {
            context = new AudioContext();
            routeContext(context);
        }
        const here = context;
        void here.resume();
        void sound(here, tone).then((buffer) => {
            if (!buffer) return;
            const source = here.createBufferSource();
            const gain = here.createGain();
            source.buffer = buffer;
            gain.gain.value = volume / 100;
            source.connect(gain).connect(here.destination);
            source.start();
        });
    } catch {
        // No sound: the microphone works without it.
    }
}

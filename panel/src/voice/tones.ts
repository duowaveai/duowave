// The talk's two sounds (docs/plans/audio-interface-2.md, «К4. Сигналы»): «слушаю» when the microphone opens, by the
// button or by itself after our question; «услышала» when the thought ended and went to be answered. Both are Handy's
// marimba as made, the same as the gateway's (crates/duowave-ears/src/channel/mouth.rs `tones`), the owner's pick of
// 06.12; the dictation has it a fourth higher. Here a small MP3 copy of the files (voice/sounds/), so the panel the
// station carries grows by kilobytes only. Everything else is said in words. The switch and the volume: «Настройки» →
// «Голос и слух» → «Звуки разговора», kept in this browser, on and at full volume by default.

import { routeContext } from './devices';
import heardFile from './sounds/marimba_stop.mp3?url';
import listenFile from './sounds/marimba_start.mp3?url';

/**
 * How long after «слушаю» the panel does not take sound for speech (the microphone hears it): the marimba's strike and
 * the loud part of its ring, as the gateway's `tones::QUIET_MS`. Its quiet tail is the room's noise.
 */
export const LISTEN_TONE_MS = 300;

const KEY = 'duowave.micSounds';
const VOLUME_KEY = 'duowave.micSoundsVolume';

type Tone = 'listen' | 'heard';

const FILES: Record<Tone, string> = { listen: listenFile, heard: heardFile };

let context: AudioContext | null = null;
/** The sounds decoded once for the context. */
const decoded = new Map<Tone, Promise<AudioBuffer | null>>();

/** Whether the talk's sounds play. */
export function micSounds(): boolean {
    try {
        return localStorage.getItem(KEY) !== 'off';
    } catch {
        return true;
    }
}

/** Turn the talk's sounds on or off. */
export function setMicSounds(on: boolean): void {
    try {
        localStorage.setItem(KEY, on ? 'on' : 'off');
    } catch {
        // Storage closed: the sounds stay as by default.
    }
}

/** How loud the talk's sounds play, in percent of the marimba as made. */
export function micSoundsVolume(): number {
    try {
        const saved = localStorage.getItem(VOLUME_KEY);
        const volume = saved === null ? 100 : Number(saved);
        return Number.isFinite(volume) ? Math.min(100, Math.max(0, Math.round(volume))) : 100;
    } catch {
        return 100;
    }
}

/** Set the talk's sounds' volume, in percent. */
export function setMicSoundsVolume(volume: number): void {
    try {
        localStorage.setItem(VOLUME_KEY, String(Math.min(100, Math.max(0, Math.round(volume)))));
    } catch {
        // Storage closed: full volume, as by default.
    }
}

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

/** Play a sound if the sounds are on. If it cannot (the browser gave no sound), nothing is said. */
export function playTone(tone: Tone): void {
    const volume = micSoundsVolume();
    if (!micSounds() || volume <= 0) return;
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

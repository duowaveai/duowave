#!/usr/bin/env python3
"""The sounds of a call («Разговор»): its start, its end and the two marks of a turn, made here from nothing.

    uv run --with numpy --with scipy scripts/dev/call-sounds.py

Writes crates/duowave-dictation/sounds/call_*.wav (the gateway plays them) and, with ffmpeg on the path,
panel/src/voice/sounds/call_*.mp3 (the panel in a browser plays them). The owner's choice by ear of 26.12.2026: four
quick round drops begin a call, three lower and slower ones end it; a muffled tom marks «you have finished» and, its
tone rising, «you may speak».
"""

import pathlib
import shutil
import subprocess

import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, fftconvolve, sosfilt

ROOT = pathlib.Path(__file__).resolve().parents[2]
WAVS = ROOT / "crates/duowave-dictation/sounds"
MP3S = ROOT / "panel/src/voice/sounds"
RATE = 48_000


def seconds(length):
    return np.arange(int(RATE * length)) / RATE


def filtered(sound, hz, kind):
    return sosfilt(butter(2, hz, kind, fs=RATE, output="sos"), sound)


def swell(count, ms):
    """Rises from nothing over `ms`, then stays."""
    rise = max(1, int(RATE * ms / 1000))
    level = np.ones(count)
    level[:rise] = 0.5 - 0.5 * np.cos(np.pi * np.arange(rise) / rise)
    return level


def tone(hz):
    return np.sin(2 * np.pi * np.cumsum(hz) / RATE)


def drop(hz, half, shape, tail):
    """A round drop: its pitch settles in a few ms, a quick swell, a quick fall, a faint ring after it."""
    t = seconds(0.3)
    late = np.maximum(0, t - 0.005) * 1000
    fall = np.exp(-((late / (half / 0.693 ** (1 / shape))) ** shape))
    level = swell(len(t), 5) * ((1 - tail) * fall + tail * np.exp(-late / 20))
    pitch = hz * (1 + 0.18 * np.exp(-t / 0.0025))
    return level * (tone(pitch) + 0.03 * tone(3 * pitch) * np.exp(-late / 5))


def drops(hz, at, levels, length, **shape):
    sound = np.zeros(int(RATE * length))
    for start, level in zip(at, levels):
        begin = int(RATE * (start + 0.004))
        one = drop(hz, **shape)[: len(sound) - begin]
        sound[begin : begin + len(one)] += level * one
    return sound


def tom(from_hz, to_hz, decay, rise, glide, length, past):
    """A tom with a cloth on its skin: the drum's own modes, hardly any stick, everything above 180 Hz taken down.

    `past`: how much of the noise was used before this sound when it was chosen; its skin and its room come from the
    noise after that, so it is the very sound the owner heard."""
    noise = np.random.default_rng(7)
    noise.standard_normal(past)
    t = seconds(0.55)
    pitch = to_hz + (from_hz - to_hz) * np.exp(-t / glide)
    body = (
        tone(pitch)
        + 0.30 * tone(1.59 * pitch) * np.exp(-t / 0.045)
        + 0.16 * tone(2.14 * pitch) * np.exp(-t / 0.03)
    )
    skin = filtered(filtered(noise.standard_normal(len(t)), 150, "high"), 600, "low") * np.exp(-t / 0.010) * 0.15
    sound = (body * np.exp(-t / decay) + skin) * swell(len(t), rise)
    room = seconds(0.22)
    echo = filtered(noise.standard_normal(len(room)), 700, "low") * np.exp(-room * 6.9 / 0.22)
    echo /= np.sqrt(np.sum(echo**2))
    sound = sound[: int(RATE * length)]
    return filtered(sound + 0.05 * fftconvolve(sound, echo)[: len(sound)], 180, "low")


def finished(sound, peak):
    """No rumble under it, silence at its end, its loudest sample at `peak`."""
    sound = filtered(sound, 35, "high")
    fade = int(RATE * 0.05)
    sound[-fade:] *= 0.5 + 0.5 * np.cos(np.pi * np.arange(fade) / fade)
    return sound * peak / np.max(np.abs(sound))


SOUNDS = {
    "call_start": finished(
        drops(969, (0, 0.070, 0.139, 0.218), (0.97, 0.68, 0.63, 1), 0.33, half=7, shape=1.57, tail=0.04), 0.31
    ),
    "call_end": finished(drops(731, (0, 0.093, 0.185), (1, 0.71, 0.68), 0.33, half=6.6, shape=0.95, tail=0.06), 0.36),
    "call_heard": finished(tom(168, 124, decay=0.09, rise=9, glide=0.04, length=0.45, past=0), 0.264),
    "call_yours": finished(
        tom(140, 206, decay=0.12, rise=14, glide=0.07, length=0.50, past=337_920), 0.185
    ),
}

for name, sound in SOUNDS.items():
    wav = WAVS / f"{name}.wav"
    wavfile.write(wav, RATE, (sound * 32767).astype(np.int16))
    print(f"{wav.relative_to(ROOT)}: {len(sound) / RATE:.2f} s")
    if shutil.which("ffmpeg"):
        mp3 = MP3S / f"{name}.mp3"
        subprocess.run(
            ["ffmpeg", "-v", "error", "-y", "-i", str(wav), "-map_metadata", "-1", "-b:a", "96k", str(mp3)], check=True
        )

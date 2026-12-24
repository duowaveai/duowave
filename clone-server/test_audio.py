"""The cut of long pauses. Run with any engine's Python (numpy is all it needs), not shipped with the app:

    python3 clone-server/test_audio.py
"""
import sys
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from voicelab.audio import shorten_pauses  # noqa: E402

RATE = 24000


def speech(seconds: float) -> np.ndarray:
    return (0.3 * np.sin(np.arange(int(seconds * RATE)) * 2 * np.pi * 200 / RATE)).astype(np.float32)


def quiet(seconds: float) -> np.ndarray:
    return np.full(int(seconds * RATE), 1e-4, dtype=np.float32)


class ShortenPauses(unittest.TestCase):
    def test_a_long_pause_is_cut_to_half_a_second_and_the_words_stay(self):
        said = np.concatenate([speech(1), quiet(1.1), speech(1), quiet(0.8), speech(1)])
        cut = shorten_pauses(said, RATE)
        self.assertAlmostEqual(cut.size / RATE, 4.0, places=2)
        np.testing.assert_array_equal(cut[:RATE], said[:RATE])
        np.testing.assert_array_equal(cut[-RATE:], said[-RATE:])
        self.assertLess(float(np.abs(cut[int(1.02 * RATE) : int(1.48 * RATE)]).max()), 1e-3)

    def test_an_ordinary_stop_and_the_edges_stay(self):
        said = np.concatenate([quiet(0.9), speech(1), quiet(0.46), speech(1), quiet(0.9)])
        self.assertIs(shorten_pauses(said, RATE), said)

    def test_nothing_or_silence_goes_through(self):
        for said in (np.zeros(0, dtype=np.float32), quiet(2), speech(0.01)):
            self.assertEqual(shorten_pauses(said, RATE).size, said.size)


if __name__ == "__main__":
    unittest.main()

# clone-server — your own voice: imprint and synthesis

The panel's «Models → Voice → ＋ Your own voice» takes a **voice imprint** from the owner's recordings and turns it on for
the station. There is no training: the models are zero-shot. 5–8 seconds of clean speech and its words become a voice
(`voice.pt`) that the model repeats on any phrase. The recordings are kept with the voice, so it can be fine-tuned on
them later.

Four models. The code is Apache-2.0 (VoXtream3: MIT), but the weights decide what is allowed: OmniVoice's and
VoXtream3's are CC BY-NC 4.0 (fine at home, not for money); CosyVoice 3's model page says "for academic purposes only";
VoxCPM 2 is Apache-2.0 throughout, code and weights. On a Mac's GPU VoxCPM runs in float32 (in half precision it glitches, the
authors chose so), so it takes twice the memory of OmniVoice.

| | OmniVoice (k2-fsa) | CosyVoice 3 (FunAudioLLM) | VoxCPM 2 (OpenBMB) | VoXtream3 (herimor) |
|---|---|---|---|---|
| Mac, Apple Silicon | GPU (MPS) | CPU | GPU (MPS, float32) | CPU, faster than speech |
| Linux + NVIDIA | CUDA | CUDA | CUDA | CUDA |
| Linux without NVIDIA | CPU, slow | CPU, slow | CPU, slow | CPU |
| Windows + NVIDIA | CUDA | no | CUDA | CUDA |
| Windows without NVIDIA | no | no | no | CPU |
| Intel Mac, gateway in Docker | no | no | no | no |

The gateway works out what runs where by itself: OS, CPU, RAM, disk, `nvidia-smi`, Docker
(`gateway/src/voice_lab/platform.rs`).

## How it works

- `runtime/<engine>/` — the model's environment: `env` (its own Python and torch: the models need different torch
  versions, and one process holds only one) and `hf-cache` with the weights; CosyVoice also has `repo` (commit
  074ca6dc), `pretrained` and `wetext-mirror`, VoXtream3 `espeak` (espeak-ng's data by a short path) and
  `cache`. Installed with a button in the panel through `uv` (`gateway/src/voice_lab/engine_installer.rs`), versions in `requirements/`. If a ready test bench
  `../self-voice-tests` is next to it, its environment is copied (on a Mac that is an APFS clone and takes no space).
- `imprint.py` — the one-off "take an imprint" job: the best 5–8 s stretch of speech → `ref.wav`; the words from our
  recognition; `voice.pt`; three trial phrases; `meta.json`. Progress goes to stdout as JSON lines.
- `server.py` — synthesis with one model's voices, the same OpenAI-compatible API as `tts-server`:
  `POST /v1/audio/speech {"model", "voice": "<id>", "input"}` → WAV 24 kHz (VoxCPM: 48 kHz, the gateway converts it);
  `GET /health` (with the server's memory). Ports: omnivoice 8093, cosyvoice3 8094, voxcpm 8095,
  voxtream3 8096. The gateway starts and
  stops it; it runs only while a custom voice of this model is selected.
- `voicelab/` — shared code: WAV and picking the sample (`audio.py`), the models (`engines.py`), memory (`limits.py`).

Voices live in `data/voice-lab/voices/<id>/`: `meta.json`, `ref.wav`, `voice.pt`, `samples/`, `takes/`. They never go
into git. The gateway puts character voices from packages in the same place, in `c-<package>-<character>-<model>/`
(`meta.json` with `origin: "package"`), and removes them with the package; when there is no snapshot for the model or
the weights' revision differs, the snapshot is taken from the package's `ref.wav` (`imprint.py --ref-text`: the words
are known, no recognition needed).

## Memory

The computation must not squeeze the station, and the owner does not set numbers in gigabytes, so the protection is
automatic:

- **before the start** the gateway compares what the model needs (past runs' measurements plus 15 %, an estimate until
  the first measurement) with the free memory minus a reserve for the station (2 GB or 6 % of memory,
  `VOICE_LAB_RESERVE_MB`). Not enough is a warning, not a refusal: the panel shows the numbers and starts "anyway"
  (`"anyway": true`, without it the answer is 428). There is no refusal at all: if the computer is already short of
  memory (pressure, swapping to disk, video memory), that is also a warning, and the owner decides whether to start
  "anyway";
- **during the imprint** the gateway's watchdog checks the system every 2 seconds and stops the computation if the Mac
  swaps to disk for 6 seconds in a row (more than 10 MB/s) or memory pressure rises: the station comes first. A run
  started "anyway" is not stopped by a long pressure warning, since the owner saw it; critical pressure and swapping
  still stop it;
- **the crash ceiling** is one and a half times what is needed (at least +1 GB): the process measures its own memory
  every second (on a Mac phys_footprint with video memory: RSS does not see it) and exits with a clear reason, and a
  little above that the kernel kills it — `taskpolicy -m … -P kill` on a Mac, a `systemd-run` scope with `MemoryMax`
  on Linux, a Job Object on Windows. So on a leak the computation dies, not the gateway; plus the allocator's ceiling
  `torch.mps/cuda.set_per_process_memory_fraction`.

The gateway remembers the peaks in `data/voice-lab/engines.json`: the imprint's from the job's result, the voice
server's from `GET /health` (`memoryMb`, `peakMb`; the largest is kept).

Measurements on an M4 Max (06.11.2026, the test bench's recording, three trial phrases):

| | time | memory peak | RTF |
|---|---|---|---|
| OmniVoice, imprint on CPU | 56 s | 3.0 GB | 5.7 |
| OmniVoice, imprint on MPS | 17 s | 6.5 GB | 1.2 |
| OmniVoice, server on CPU | start 13.5 s | 0.8 GB | ~4.4 |
| OmniVoice, server on MPS: load → after two 5.5 s phrases | start 6.8 s | 4.1 → 5.4 GB | 0.8 |
| CosyVoice 3, loading on CPU | — | > 6.5 GB | — |
| VoxCPM, imprint on CPU (bf16; loading passes through a float32 copy) | — | peak 11.9, working 7.5 GB | 9.4 |
| VoxCPM, server on MPS (float32, 48 kHz) | start ~75 s | 11.8, peak 14.3 GB | 1.3 |
| VoXtream3, server on CPU, 8 threads (24.12.2026, five voices) | start 16 s | 6.0 GB | 0.21–0.36 |
| OmniVoice, install "from scratch" with the button (empty uv cache, no test bench) | 1 min 46 s | — | — |

An install from scratch downloads about 1 GB of packages and 3 GB of weights (`k2-fsa/OmniVoice` @ c5fdb5cc, 13 files);
on disk `runtime/omnivoice` takes about 4 GB, plus about 1 GB of uv cache.

That is why the imprint is taken on the CPU: that way it needs half the memory. The voice speaks on the GPU.

## By hand

```bash
# an imprint (the gateway does the same with the button)
runtime/omnivoice/env/bin/python imprint.py --engine omnivoice --runtime runtime/omnivoice \
  --takes take1.wav take2.wav --out ../data/voice-lab/voices/v-test --name "Мой голос" \
  --asr-url http://127.0.0.1:8090/v1 --device cpu --mem-limit-mb 4000 --samples '["Привет!"]'

# an imprint from a ready sample with known words (how the gateway takes character voices)
runtime/omnivoice/env/bin/python imprint.py --engine omnivoice --runtime runtime/omnivoice \
  --takes ref.wav --ref-text "Слова образца." --out ../data/voice-lab/voices/c-test --name "Персонаж" --device cpu

# the server
runtime/omnivoice/env/bin/python server.py --engine omnivoice --runtime runtime/omnivoice \
  --voices ../data/voice-lab/voices --port 8093
curl -s localhost:8093/health
```

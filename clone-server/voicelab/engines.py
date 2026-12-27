"""The zero-shot engines a voice imprint is taken with: OmniVoice (k2-fsa; code Apache-2.0, weights CC BY-NC 4.0),
CosyVoice 3 (FunAudioLLM; Apache-2.0, its model page says academic use only), VoxCPM (OpenBMB; Apache-2.0 whole —
the code and the weights) and VoXtream3 (herimor; code MIT, weights CC BY-NC 4.0). No training: a few seconds of the
owner's speech and its words become the voice.

Each engine lives in its own environment under clone-server/runtime/<engine>/ (env, hf-cache; CosyVoice also its repo,
weights and the wetext mirror): their torch versions differ, and a process loads one torch. This module is imported
inside that environment only.
"""
from __future__ import annotations

import os
import re
import shutil
import sys
from pathlib import Path

import numpy as np

from voicelab.audio import shorten_pauses

ENGINES = ("omnivoice", "cosyvoice3", "voxcpm", "voxtream3")

#: A sentence's end for join_short_sentences: a full stop, !, ? or an ellipsis, then whitespace.
SENTENCE_END = re.compile(r"(?<=[.!?…])\s+")


def join_short_sentences(text: str, minimum: int = 20) -> str:
    """A sentence too short is joined to the next one with a comma — for CosyVoice (synthesize below).

    CosyVoice makes every sentence a piece of its own, and a very short one («Да, сэр.») after a long reference
    comes out in another timbre: campplus on the Jarvis clone gave 0.38 against 0.81 for the same words as one
    sentence. 20 characters covers «Да, сэр.», «Конечно.», «Слушаюсь.», «Yes, sir.» and the like.
    """
    pieces = [piece for piece in SENTENCE_END.split(text.strip()) if piece.strip()]
    joined: list[str] = []
    for piece in pieces:
        if joined and len(joined[-1].rstrip(".!?… ")) < minimum:
            joined[-1] = joined[-1].rstrip(".!?… ") + ", " + piece[:1].lower() + piece[1:]
        else:
            joined.append(piece)
    return " ".join(joined)


def prepare_environment(runtime: Path) -> None:
    """Weights come from the runtime's own cache and never from the network while serving or imprinting."""
    os.environ.setdefault("HF_HOME", str(runtime / "hf-cache"))
    os.environ.setdefault("HF_HUB_OFFLINE", "1")
    os.environ.setdefault("TRANSFORMERS_OFFLINE", "1")
    os.environ.setdefault("TOKENIZERS_PARALLELISM", "false")


def pick_device(torch_module, engine: str, wanted: str = "auto") -> str:
    """cuda → mps → cpu; CosyVoice and VoXtream3 have no MPS path (they run on the CPU of a Mac)."""
    if wanted != "auto":
        return wanted
    if torch_module.cuda.is_available():
        return "cuda"
    if engine in ("omnivoice", "voxcpm") and torch_module.backends.mps.is_available():
        return "mps"
    return "cpu"


class OmniVoiceEngine:
    name = "omnivoice"
    rate = 24000

    def __init__(self, runtime: Path, device: str, threads: int):
        import torch
        from omnivoice import OmniVoice, VoiceClonePrompt

        torch.set_num_threads(max(1, threads))
        self.torch = torch
        self.device = device
        self.prompt_class = VoiceClonePrompt
        dtype = torch.float16 if device in ("mps", "cuda") else torch.float32
        # No asr_device: with the reference's words given, OmniVoice never loads its Whisper (1.6 GB).
        self.model = OmniVoice.from_pretrained("k2-fsa/OmniVoice", device_map=device, dtype=dtype)

    def imprint(self, reference: Path, words: str, out: Path) -> None:
        prompt = self.model.create_voice_clone_prompt(ref_audio=str(reference), ref_text=words)
        prompt.save(str(out / "voice.pt"))

    def load_voice(self, folder: Path):
        return self.prompt_class.load(str(folder / "voice.pt"))

    def synthesize(self, text: str, voice, gone=lambda: False) -> np.ndarray:
        audio = self.model.generate(text=text, voice_clone_prompt=voice)
        return np.asarray(audio[0], dtype=np.float32).reshape(-1)


class CosyVoice3Engine:
    name = "cosyvoice3"
    #: CosyVoice 3 wants this before the reference's words (its example.py).
    PROMPT_PREFIX = "You are a helpful assistant.<|endofprompt|>"
    WEIGHTS = "Fun-CosyVoice3-0.5B-2512"

    def __init__(self, runtime: Path, device: str, threads: int):
        sys.path[:0] = [str(runtime / "repo"), str(runtime / "repo" / "third_party" / "Matcha-TTS")]
        mirror = runtime / "wetext-mirror"
        if (mirror / "en" / "tn" / "tagger.fst").exists():
            # The text normaliser's grammars from the local mirror: modelscope refuses or rate-limits downloads.
            import wetext.wetext as wetext_module

            wetext_module.snapshot_download = lambda *args, **kwargs: str(mirror)
        import torch
        from cosyvoice.cli.cosyvoice import CosyVoice3

        torch.set_num_threads(max(1, threads))
        self.torch = torch
        self.device = device
        self.model = CosyVoice3(str(runtime / "pretrained" / self.WEIGHTS))
        self.rate = int(self.model.sample_rate)

    def imprint(self, reference: Path, words: str, out: Path) -> None:
        key = "imprint"
        self.model.add_zero_shot_spk(self.PROMPT_PREFIX + words, str(reference), key)
        self.torch.save(self.model.frontend.spk2info.pop(key), str(out / "voice.pt"))

    def load_voice(self, folder: Path):
        key = f"own-{folder.name}"
        where = getattr(self.model.frontend, "device", "cpu")
        self.model.frontend.spk2info[key] = self.torch.load(str(folder / "voice.pt"), map_location=where, weights_only=True)
        return key

    def synthesize(self, text: str, voice, gone=lambda: False) -> np.ndarray:
        parts = [
            output["tts_speech"].squeeze().detach().cpu().numpy().astype(np.float32)
            for output in while_wanted(
                self.model.inference_zero_shot(join_short_sentences(text), "", "", zero_shot_spk_id=voice, stream=False),
                gone,
            )
        ]
        return np.concatenate(parts) if parts else np.zeros(0, dtype=np.float32)


class VoxCPMEngine:
    """VoxCPM2 (OpenBMB, 2.3B) — 48 kHz, 30 languages with Russian among them. The model itself decides the dtype:
    on MPS it must run in float32 (half precision glitches into retries), so it takes about twice OmniVoice's memory
    there — the gateway's memory guard learns the real peak from the first run."""

    name = "voxcpm"

    def __init__(self, runtime: Path, device: str, threads: int):
        import torch
        from voxcpm import VoxCPM

        torch.set_num_threads(max(1, threads))
        self.torch = torch
        self.device = device
        # The denoiser is a ModelScope model the reference does not need, and torch.compile of a two-billion model
        # costs minutes of start; the server warms up with a real phrase instead (server.py).
        self.model = VoxCPM.from_pretrained(
            "openbmb/VoxCPM2", load_denoiser=False, optimize=False, local_files_only=True, device=device
        )
        self.rate = int(self.model.tts_model.sample_rate)

    def imprint(self, reference: Path, words: str, out: Path) -> None:
        # No separate speaker artifact: every synthesis is given the reference and its words again. voice.pt keeps
        # the words; ref.wav, picked by the imprint, is already next to them.
        self.torch.save({"words": words}, str(out / "voice.pt"))

    def load_voice(self, folder: Path):
        words = self.torch.load(str(folder / "voice.pt"), weights_only=True)["words"]
        return str(folder / "ref.wav"), str(words)

    def synthesize(self, text: str, voice, gone=lambda: False) -> np.ndarray:
        reference, words = voice
        # The demo's «ultimate cloning»: the reference for the timbre, its exact words for the manner.
        audio = self.model.generate(
            text=text, reference_wav_path=reference, prompt_wav_path=reference, prompt_text=words
        )
        return np.asarray(audio, dtype=np.float32).reshape(-1)


class VoXtream3Engine:
    """VoXtream3 — quicker than speech on a plain processor: there its transformers run in llama.cpp (q8), on NVIDIA in
    PyTorch. The voice is the reference alone, its words are not used."""

    name = "voxtream3"
    REPO = "herimor/voxtream3"
    REVISION = "85b52c66842b2b6547455be1c258a25d306b09b4"
    #: What the processor needs of the weights, and what a video card does.
    CPU_FILES = ("*.json", "*.gguf", "model_cpu.safetensors")
    CUDA_FILES = ("*.json", "model.safetensors")
    #: The speaker encoder (PalabraAI, MIT) comes through torch.hub from a branch: its code and weights are pinned here
    #: and laid where torch.hub looks first.
    SPEAKER_CODE = (
        "https://github.com/PalabraAI/redimnet2/archive/c5bbe0b76e37df698c403f8844e41304ceab6307.zip",
        "c4e0367c9f844c4e8a7869afd424749d083411b6a37be11e9e0139db46ed8cfb",
    )
    SPEAKER_WEIGHTS = (
        "https://github.com/PalabraAI/redimnet2/releases/download/v1.0.0/b3-vb2+vox2+cnc2_v0-lm.pt",
        "b64989536ef8822447d72517ad9019b870a951e85a3f176f0ed42d2a4c3d811d",
    )

    def __init__(self, runtime: Path, device: str, threads: int):
        self.environment(runtime)
        import json

        import torch
        from huggingface_hub import snapshot_download
        from voxtream.generator import SpeechGenerator, SpeechGeneratorConfig
        from voxtream.resources import find_file
        from voxtream.utils.text.phonemizer import ESpeak

        # Phonemes come from the espeak-ng library of its own wheel; only its search for the command line is in the way.
        ESpeak._ESPEAK_LIB = ESpeak._ESPEAK_LIB or "espeak-ng"
        ESpeak._SUPPORTED_LANGS = ESpeak._SUPPORTED_LANGS or {"en-us": "English"}
        ESpeak._SUPPORTED_LANGS_BACKEND = "espeak-ng"
        ESpeak.is_available = classmethod(lambda cls: True)
        torch.set_num_threads(max(1, threads))
        self.torch = torch
        # It takes the video card by itself when there is one.
        self.device = "cuda" if torch.cuda.is_available() else "cpu"
        files = self.CUDA_FILES if self.device == "cuda" else self.CPU_FILES
        weights = snapshot_download(self.REPO, revision=self.REVISION, allow_patterns=list(files))
        config = json.loads(Path(find_file("configs/generator.json")).read_text(encoding="utf-8"))
        config.update(model_repo=weights, gguf_dir=weights, cpu_threads=max(1, threads))
        rates = json.loads(Path(find_file("configs/speaking_rate.json")).read_text(encoding="utf-8"))
        self.model = SpeechGenerator(SpeechGeneratorConfig(**config), rates)
        self.rate = int(config["mimi_sr"])

    @staticmethod
    def environment(runtime: Path) -> None:
        """All it keeps stays in the runtime: torch.hub's folder and the copy of the stress rules it makes. espeak-ng
        holds the path of its data in 160 bytes, so the data lies near the top of the runtime, not in the environment."""
        os.environ["TORCH_HOME"] = str(runtime / "hf-cache" / "torch")
        os.environ["XDG_CACHE_HOME"] = str(runtime / "cache")
        import espeakng_loader

        data = runtime / "espeak"
        if not (data / "phontab").is_file():
            shutil.rmtree(data, ignore_errors=True)
            shutil.copytree(espeakng_loader.get_data_path(), data)
        espeakng_loader.get_data_path = lambda: str(data)
        os.environ["ESPEAK_DATA_PATH"] = str(data)
        os.environ["ESPEAK_LIBRARY"] = espeakng_loader.get_library_path()

    @classmethod
    def fetch(cls, runtime: Path) -> None:
        """The install's download: the pinned speaker encoder, then one phrase, which brings the rest of what it reads
        (the weights, Kyutai's Mimi, RUAccent's stress dictionaries)."""
        import hashlib
        import io
        import zipfile

        import requests

        def pinned(url: str, digest: str) -> bytes:
            answer = requests.get(url, timeout=60)
            answer.raise_for_status()
            if hashlib.sha256(answer.content).hexdigest() != digest:
                raise RuntimeError(f"not the pinned file: {url}")
            return answer.content

        hub = runtime / "hf-cache" / "torch" / "hub"
        weights = hub / "checkpoints" / cls.SPEAKER_WEIGHTS[0].rsplit("/", 1)[1]
        code = hub / "PalabraAI_redimnet2_main"
        if not code.is_dir():
            unpacked = hub / "unpacked"
            shutil.rmtree(unpacked, ignore_errors=True)
            zipfile.ZipFile(io.BytesIO(pinned(*cls.SPEAKER_CODE))).extractall(unpacked)
            next(unpacked.iterdir()).rename(code)
            unpacked.rmdir()
        if not weights.is_file():
            weights.parent.mkdir(parents=True, exist_ok=True)
            part = weights.with_suffix(".part")
            part.write_bytes(pinned(*cls.SPEAKER_WEIGHTS))
            part.replace(weights)
        engine = cls(runtime, "auto", 4)
        from voxtream.resources import find_file

        example = Path(find_file("assets/audio/english_male.flac"))
        engine.synthesize("Проверка голоса, всё на месте.", (example, engine.model.encode_prompt(example)))

    def imprint(self, reference: Path, words: str, out: Path) -> None:
        codes, speaker = self.model.encode_prompt(reference)
        self.torch.save({"codes": codes.cpu(), "speaker": speaker.cpu()}, str(out / "voice.pt"))

    def load_voice(self, folder: Path):
        voice = self.torch.load(str(folder / "voice.pt"), map_location=self.device, weights_only=True)
        return folder / "ref.wav", (voice["codes"], voice["speaker"])

    def synthesize(self, text: str, voice, gone=lambda: False) -> np.ndarray:
        reference, encoding = voice
        # Without a language it takes the text for English.
        language = None
        if re.search("[а-яё]", text.lower()):
            language = "uk" if re.search("[іїєґ]", text.lower()) else "ru"
        frames = [
            np.asarray(frame, dtype=np.float32).reshape(-1)
            for frame, _ in while_wanted(
                self.model.generate_stream(
                    prompt_audio_path=reference, prompt_encoding=encoding, text=text, language=language
                ),
                gone,
            )
        ]
        if not frames:
            return np.zeros(0, dtype=np.float32)
        # Between sentences it sometimes stops for a second and more.
        return shorten_pauses(np.concatenate(frames), self.rate)


def while_wanted(parts, gone):
    """The parts of a phrase as the model gives them, until whoever asked hangs up: the model then stops in the middle
    instead of finishing for nobody. OmniVoice and VoxCPM give a phrase in one piece and cannot stop."""
    for part in parts:
        if gone():
            raise ConnectionResetError
        yield part


def load_engine(name: str, runtime: Path, device: str, threads: int):
    if name == "omnivoice":
        return OmniVoiceEngine(runtime, device, threads)
    if name == "cosyvoice3":
        return CosyVoice3Engine(runtime, device, threads)
    if name == "voxcpm":
        return VoxCPMEngine(runtime, device, threads)
    if name == "voxtream3":
        return VoXtream3Engine(runtime, device, threads)
    raise ValueError(f"unknown engine {name!r} (have {', '.join(ENGINES)})")

"""One voice model in a process of its own, kept up between phrases: Pokka, Supertonic or GigaEdge (server.py starts it,
see VoiceWorker). It ends when its stdin closes, so it never outlives the server.

    <Pokka's python>  worker.py pokka    <model folder>
    <Supertonic's python>  worker.py supertonic <model folder>
    <any python with numpy> worker.py gigaedge <model .gguf> --library <the unpacked audio.cpp library folder>

In: a line of JSON per phrase, {"text", "voice"}. Out: a line of JSON, {"rate", "bytes"} followed by that many bytes of
16-bit mono PCM, or {"error"}; the first line of all is {"voices": [...]} once the model is loaded. The text is never
logged.
"""
from __future__ import annotations

import argparse
import ctypes
import json
import os
import sys
import threading
import time
from pathlib import Path

import numpy as np

THREADS = max(1, min(4, (os.cpu_count() or 4) // 2))
# Pokka's own runtime takes every core and waits for the slowest: on a busy computer a phrase took it three times as long
# as with four, and on a calm one twice (31.12).
os.environ.setdefault("RAYON_NUM_THREADS", str(THREADS))


class Pokka:
    """Pokka (Apache-2.0): its own Rust runtime, on the processor. Its studio voices of the languages in `languages`."""

    languages = ("ru", "en")

    def __init__(self, folder: Path) -> None:
        from pokka import PokkaTTS

        self.tts = PokkaTTS.from_pretrained(str(folder), backend="cpu")
        listed = json.loads((folder / "voices" / "voices.json").read_text(encoding="utf-8"))["voices"]
        self.lang = {
            voice["id"]: voice["lang"]
            for voice in listed
            if voice["lang"] in self.languages and (folder / "voices" / voice["preset_file"]).is_file()
        }
        self.voices = list(self.lang)

    def say(self, text: str, voice: str) -> tuple[np.ndarray, int]:
        audio, _ = self.tts.generate(text, self.lang[voice], voice=voice)
        return np.asarray(audio, dtype=np.float32).reshape(-1), 24000


class Supertonic:
    """Supertonic 3 (code MIT, weights OpenRAIL-M) by its own package over onnxruntime, on the processor. A voice is
    `<language>-<style>`: every style speaks every language of the model, so the language stands in the name."""

    # The largest of its four networks: it lies beside the others' folder and is downloaded last, so the model is whole.
    MAIN = "vector_estimator.bin"

    def __init__(self, folder: Path) -> None:
        from supertonic import TTS, loader

        loader.VECTOR_EST_ONNX_REL_PATH = Path(self.MAIN)
        self.tts = TTS(model_dir=str(folder), auto_download=False, intra_op_num_threads=THREADS)
        self.styles: dict[str, object] = {}
        self.voices = [f"uk-{path.stem.lower()}" for path in sorted((folder / "voice_styles").glob("*.json"))]

    def say(self, text: str, voice: str) -> tuple[np.ndarray, int]:
        language, style = voice.split("-", 1)
        if style not in self.styles:
            self.styles[style] = self.tts.get_voice_style(style.upper())
        audio, _ = self.tts.synthesize(text, voice_style=self.styles[style], lang=language)
        return np.asarray(audio, dtype=np.float32).reshape(-1), int(self.tts.sample_rate)


class GigaEdge:
    """GigaEdge TTS (Sber, MIT) by audio.cpp's C library (Apache-2.0). It reads numbers, dates and Latin words itself."""

    voices = ["voice_1", "voice_2"]

    @staticmethod
    def load(library: Path) -> ctypes.CDLL:
        names = {"win32": ("audiocpp.dll",), "darwin": ("libaudiocpp*.dylib",)}.get(sys.platform, ("libaudiocpp.so*",))
        found = sorted(path for name in names for path in library.rglob(name) if path.is_file())
        if not found:
            raise RuntimeError(f"no audio.cpp library in {library}")
        if sys.platform == "win32":
            os.add_dll_directory(str(found[0].parent))
        # It speaks on the processor: without this a Mac builds the library's GPU programs first, 15 s of the first start.
        os.environ["GGML_METAL_DEVICES"] = "0"
        lib = ctypes.CDLL(str(found[0]))
        lib.audiocpp_abi_version.restype = ctypes.c_uint32
        if lib.audiocpp_abi_version() >> 16 != 0:
            raise RuntimeError("another major version of audio.cpp's library")
        return lib

    def __init__(self, model: Path, library: Path) -> None:
        lib = self.lib = self.load(library)
        handle, text, out = ctypes.c_void_p, ctypes.c_char_p, ctypes.POINTER(ctypes.c_void_p)

        class Backend(ctypes.Structure):
            _fields_ = [("backend", text), ("device", ctypes.c_int), ("threads", ctypes.c_int)]

        class Config(ctypes.Structure):
            _fields_ = [("family", text), ("config", text), ("weight", text), ("spec", text)]

        def call(name: str, result, *args):
            function = getattr(lib, f"audiocpp_{name}")
            function.restype, function.argtypes = result, list(args)

        call("last_error", text)
        call("options_create", handle)
        call("options_set", ctypes.c_int, handle, text, text)
        call("registry_create", ctypes.c_int, text, out)
        call("model_load", ctypes.c_int, handle, text, ctypes.POINTER(Config), handle, out)
        call("session_create", ctypes.c_int, handle, text, text, ctypes.POINTER(Backend), handle, out)
        call("session_run", ctypes.c_int, handle, handle, out)
        call("request_create", handle)
        call("request_free", None, handle)
        call("request_set_text", ctypes.c_int, handle, text, text)
        call("request_set_option", ctypes.c_int, handle, text, text)
        call("result_free", None, handle)
        call("result_audio", ctypes.c_int, handle, ctypes.POINTER(ctypes.POINTER(ctypes.c_float)),
             ctypes.POINTER(ctypes.c_size_t), ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int))
        options = lib.audiocpp_options_create()
        # The two CC BY-SA dictionaries («ё» and the agreement of numbers) lie beside the model, never inside it.
        self.check(lib.audiocpp_options_set(options, b"gigaedge_tts.text_data_path", os.fsencode(model.parent)))
        registry, loaded, session = handle(), handle(), handle()
        self.check(lib.audiocpp_registry_create(None, ctypes.byref(registry)))
        config, backend = Config(b"gigaedge_tts", None, None, None), Backend(b"cpu", 0, THREADS)
        self.check(lib.audiocpp_model_load(registry, os.fsencode(model), ctypes.byref(config), None, ctypes.byref(loaded)))
        self.check(lib.audiocpp_session_create(loaded, b"tts", b"offline", ctypes.byref(backend), options, ctypes.byref(session)))
        self.session = session

    def check(self, status: int) -> None:
        if status != 0:
            raise RuntimeError(f"audio.cpp: {(self.lib.audiocpp_last_error() or b'').decode('utf-8', 'replace')}")

    def say(self, text: str, voice: str) -> tuple[np.ndarray, int]:
        lib = self.lib
        request, result = lib.audiocpp_request_create(), ctypes.c_void_p()
        try:
            self.check(lib.audiocpp_request_set_text(request, text.encode("utf-8"), None))
            self.check(lib.audiocpp_request_set_option(request, b"voice_id", voice.encode()))
            self.check(lib.audiocpp_session_run(self.session, request, ctypes.byref(result)))
            samples, frames = ctypes.POINTER(ctypes.c_float)(), ctypes.c_size_t()
            rate, channels = ctypes.c_int(), ctypes.c_int()
            self.check(lib.audiocpp_result_audio(result, ctypes.byref(samples), ctypes.byref(frames), ctypes.byref(rate), ctypes.byref(channels)))
            audio = np.ctypeslib.as_array(samples, (frames.value * channels.value,)).copy()
            return audio.reshape(-1, channels.value).mean(axis=1) if channels.value > 1 else audio, rate.value
        finally:
            lib.audiocpp_result_free(result)
            lib.audiocpp_request_free(request)


def end_with_server() -> None:
    """Ends at once when the server is gone, in the middle of a phrase too: stdin is read only between phrases. On
    Windows a process keeps its parent's number, so there the phrase is finished first."""
    server = os.getppid()
    while os.name != "nt":
        time.sleep(1)
        if os.getppid() != server:
            os._exit(0)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("engine", choices=["pokka", "gigaedge", "supertonic"])
    parser.add_argument("model", type=Path, nargs="?")
    parser.add_argument("--library", type=Path)
    parser.add_argument("--check", action="store_true", help="only whether the engine loads here, without a model")
    args = parser.parse_args()
    if args.check:
        if args.engine == "pokka":
            from pokka import PokkaTTS  # noqa: F401
        elif args.engine == "supertonic":
            from supertonic import TTS, loader

            if not hasattr(loader, "VECTOR_EST_ONNX_REL_PATH"):
                raise RuntimeError(f"another supertonic: {TTS.__module__}")
        else:
            GigaEdge.load(args.library)
        return
    threading.Thread(target=end_with_server, name="server", daemon=True).start()
    # The answers go out by a copy of stdout, and stdout itself becomes the log: a library that prints cannot break them.
    out = os.fdopen(os.dup(1), "wb")
    os.dup2(2, 1)
    if os.name == "nt":
        import msvcrt

        msvcrt.setmode(out.fileno(), os.O_BINARY)

    def answer(head: dict, body: bytes = b"") -> None:
        out.write(json.dumps(head, ensure_ascii=False).encode("utf-8") + b"\n" + body)
        out.flush()

    try:
        if args.engine == "gigaedge":
            engine = GigaEdge(args.model, args.library)
        else:
            engine = (Pokka if args.engine == "pokka" else Supertonic)(args.model)
    except Exception as error:  # noqa: BLE001 - the server says why the voice is not here
        answer({"error": f"{type(error).__name__}: {error}"})
        return
    answer({"voices": engine.voices})
    for line in sys.stdin.buffer:
        try:
            asked = json.loads(line)
            audio, rate = engine.say(asked["text"], asked["voice"])
            pcm = (np.clip(audio, -1, 1) * 32767).astype("<i2").tobytes()
            answer({"rate": rate, "bytes": len(pcm)}, pcm)
        except Exception as error:  # noqa: BLE001 - one phrase that fails is not the end of the voice
            answer({"error": f"{type(error).__name__}: {error}"})


if __name__ == "__main__":
    main()

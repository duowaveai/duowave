# The trial answer of a card at the end of the install (trial.rs; docs/plans/touch-windows-linux.md, «Which computer
# fits»): Dexter-1 is loaded as its server loads it and answers an empty screen a few times. One line of JSON comes back
# on the output: how long an answer takes once the card is warm, and how much of the card's memory the model took; or
# what went wrong. After the probe of Dexter's own installer (dexter_setup/install.py, PROBE_SCRIPT).
import io
import json
import sys
import time

ANSWERS = 3


def say(**words):
    print(json.dumps(words), flush=True)


def kind_of(error):
    text = str(error).lower()
    if "out of memory" in text and "cuda" in text:
        return "cardMemory"
    if "no kernel image" in text or "not compatible with the current pytorch" in text:
        return "oldCard"
    if "not enough memory" in text or "cannot allocate memory" in text or isinstance(error, MemoryError):
        return "memory"
    return "other"


def answer(device):
    import torch

    if torch.device(device).type == "cuda" and not torch.cuda.is_available():
        return {"failed": "driver", "why": f"torch cannot use {device}"}

    from dexter_model.episode import format_task_prompt
    from dexter_server.config import CAPTURE_SIZES, PROBE_INSTRUCTION, PROMPT_DEVICE
    from dexter_server.runner import download_model_dir
    from dexter_server.server import load_runner
    from dexter_server.session import JpegFrame, build_probe
    from PIL import Image

    runner = load_runner(download_model_dir(), device)
    size = CAPTURE_SIZES[0]
    picture = io.BytesIO()
    Image.new("RGB", (size.width, size.height)).save(picture, "JPEG")
    prompt = format_task_prompt(PROBE_INSTRUCTION, PROMPT_DEVICE, size.width, size.height)
    fire = build_probe(runner.checkpoint, prompt, JpegFrame.read(picture.getvalue()))
    # The first answer builds the card's programs and is no measure of the next ones.
    runner.run(fire)
    took = []
    for _ in range(ANSWERS):
        began = time.perf_counter()
        runner.run(fire)
        took.append(time.perf_counter() - began)
    on_card = torch.device(device).type == "cuda"
    return {
        "ms": round(sorted(took)[ANSWERS // 2] * 1000),
        "memoryMb": torch.cuda.max_memory_reserved(device) // 2**20 if on_card else 0,
        "card": torch.cuda.get_device_name(device) if on_card else device,
    }


try:
    said = answer(sys.argv[1])
except Exception as error:  # noqa: BLE001 — whatever it is, it is told in words
    lines = str(error).strip().splitlines() or [type(error).__name__]
    said = {"failed": kind_of(error), "why": lines[0][:200]}
say(**said)

#!/usr/bin/env python3
"""The WSL container kit's library for the Windows installer (docs/plans/own-agent/agent-on-windows-linux.md, 3.5).

The agent's machine on Windows is a WSL container session, opened through Microsoft's `wslcsdk.dll`. It lies beside the
program (bundle.resources in desktop/src-tauri/tauri.windows.conf.json), with the kit's notice. Tauri wants both files
at desktop/src-tauri/binaries/ when the app builds for Windows. This script puts them there: the pinned package from
NuGet, checked against its SHA-256 below. A new version goes with crates/duowave-pc/src/own_agent/wslc_sys.rs, whose
calls are declared by hand from the package's `wslcsdk.h`.

    python3 scripts/release/fetch-wslc.py

Only the standard library, as fetch-uv.py.
"""

import hashlib
import io
import os
import sys
import urllib.request
import zipfile
from pathlib import Path

VERSION = "3.1.0"
SHA256 = "ae033a824fbabc0e21c0cf2575bb536042f0f384b8dcf36ac38f5f00c5ee3c40"
URL = f"https://api.nuget.org/v3-flatcontainer/microsoft.wsl.containers/{VERSION}/microsoft.wsl.containers.{VERSION}.nupkg"
# In the package, and beside the program.
FILES = {"runtimes/win-x64/native/wslcsdk.dll": "wslcsdk.dll", "NOTICE.txt": "wslcsdk-NOTICE.txt"}

ROOT = Path(__file__).resolve().parents[2]
BINARIES = ROOT / "desktop" / "src-tauri" / "binaries"


def main() -> None:
    stamp = BINARIES / "wslcsdk.version"
    here = all((BINARIES / name).is_file() for name in FILES.values())
    if here and stamp.is_file() and stamp.read_text().strip() == f"{VERSION} {SHA256}":
        print(f"fetch-wslc: {VERSION} is here already")
        return
    print(f"fetch-wslc: {URL}")
    with urllib.request.urlopen(URL, timeout=120) as response:
        data = response.read()
    digest = hashlib.sha256(data).hexdigest()
    if digest != SHA256:
        sys.exit(f"fetch-wslc: the package has SHA-256 {digest}, expected {SHA256}: not used")
    BINARIES.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BytesIO(data)) as package:
        for inside, name in FILES.items():
            partial = BINARIES / f"{name}.part"
            partial.write_bytes(package.read(inside))
            os.replace(partial, BINARIES / name)
    stamp.write_text(f"{VERSION} {SHA256}\n")
    print(f"fetch-wslc: {', '.join(FILES.values())} of {VERSION}")


if __name__ == "__main__":
    main()

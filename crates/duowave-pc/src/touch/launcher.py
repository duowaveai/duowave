# «Управление экраном»'s launcher of the Dexter-1 server (catalog.rs, `dexter_serve`): the server ends when DuoWave's pipe
# closes, then Dexter's own command line runs. A file of its own, not a Rust string: a string's line continuations drop
# the spaces that start the next line, and Python's indentation with them.
import os
import sys
import threading
import time


def _watch():
    try:
        if sys.platform == "win32":
            # On Windows whoever asks what the program's input is waits for a read of it to end, and the model's
            # libraries ask as they load (numpy/numpy#24290). So the pipe is only looked at.
            import _winapi
            import msvcrt

            while True:
                _winapi.PeekNamedPipe(msvcrt.get_osfhandle(0), 0)
                time.sleep(0.5)
        sys.stdin.buffer.read()
    finally:
        os._exit(0)


threading.Thread(target=_watch, daemon=True).start()

from dexter_server.server import main  # noqa: E402 — after the watch, so a closed pipe ends even the model's load

sys.argv[0] = "dexter-server"
main()

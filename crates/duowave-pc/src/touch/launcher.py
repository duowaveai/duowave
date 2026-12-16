# «Управление экраном»'s launcher of the Dexter-1 server (server.rs, `server_args`): the server ends when DuoWave's pipe closes,
# then Dexter's own command line runs. A file of its own, not a Rust string: a string's line continuations drop the
# spaces that start the next line, and Python's indentation with them.
import os
import sys
import threading


def _watch():
    try:
        sys.stdin.buffer.read()
    finally:
        os._exit(0)


threading.Thread(target=_watch, daemon=True).start()

from dexter_server.server import main  # noqa: E402 — after the watch, so a closed pipe ends even the model's load

sys.argv[0] = "dexter-server"
main()

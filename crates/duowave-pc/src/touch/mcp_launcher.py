# «Управление экраном»'s launcher of Dexter's MCP (session.rs, `Session::open`): it changes one thing in Dexter, then the
# MCP runs as `python -m dexter_mcp` would. A file of its own, as the server's launcher.py. Every name of Dexter's used
# here is held by a test (session.rs, `the_launcher_fits_the_pinned_dexter`).
#
# On a Mac (docs/plans/touch-ux.md, «A») DuoWave's own windows stay out of Dexter's frames. Dexter's Mac adapter can leave
# one application out of its ScreenCaptureKit filter (`MacAdapter(hidden_app_pid=…)`), but its MCP builds the adapter
# without it: here the adapter's default becomes DuoWave's process, given in DUOWAVE_HIDDEN_PID. So the pill, the border
# and the layer never reach the planner, which can neither read nor press them.
#
# On Windows and Linux (docs/plans/touch-windows-linux.md, «The door») every press asks DuoWave first. Dexter posts
# everything through one object, its `Desktop`, and here it is wrapped. A press DuoWave holds, or does not answer for in
# time, is an error to Dexter: the action fails, the queue stops at it, and the session goes on. The same wrapper puts the
# person's main screen first on X11 (`main_first`).
import json
import os
import runpy
import socket
import sys
import threading
import time
from dataclasses import replace

# How long a press waits for DuoWave's answer.
WITHIN_S = 0.5


class HeldPress(Exception):
    pass


class Door:
    # One line of JSON each way, one question at a time; an answer that came too late is passed over by its number.
    def __init__(self, address, key):
        host, port = address.rsplit(":", 1)
        self.line = socket.create_connection((host, int(port)), timeout=5)
        self.line.sendall(key.encode() + b"\n")
        self.read = b""
        self.asked = 0
        self.one = threading.Lock()

    def may(self, **press):
        with self.one:
            self.asked += 1
            try:
                self.send({"id": self.asked, "ask": "press", **press})
                said = self.answer(self.asked)
            except OSError as error:
                raise HeldPress(f"DuoWave did not answer, so nothing was pressed ({error})") from error
        if not said.get("go"):
            raise HeldPress(said.get("why") or "DuoWave held this press")

    def tell(self, what):
        with self.one:
            try:
                self.send({"tell": what})
            except OSError:
                pass

    def send(self, message):
        self.line.settimeout(WITHIN_S)
        self.line.sendall(json.dumps(message).encode() + b"\n")

    def answer(self, asked):
        until = time.monotonic() + WITHIN_S
        while True:
            while b"\n" in self.read:
                line, self.read = self.read.split(b"\n", 1)
                said = json.loads(line)
                if said.get("id") == asked:
                    return said
            self.line.settimeout(max(until - time.monotonic(), 0.001))
            more = self.line.recv(4096)
            if not more:
                raise ConnectionError("the door is closed")
            self.read += more


def main_first(rects):
    # Dexter works on the first screen of its list, and on X11 its list goes by the graphics card's outputs. The person's
    # main screen is another one there at times, and DuoWave draws its marks on it. Without an answer the list stays.
    try:
        from Xlib.display import Display

        display = Display()
        try:
            monitors = display.screen().root.xrandr_get_monitors().monitors
        finally:
            display.close()
        main = next((monitor.x, monitor.y) for monitor in monitors if monitor.primary)
    except Exception:  # noqa: BLE001 — an X server without this question, or no main screen set
        return rects
    return tuple(sorted(rects, key=lambda rect: (rect.x, rect.y) != main))


class Guarded:
    # Dexter's `Desktop`, asking at the door before a press. What presses nothing goes to Dexter's own as it is; a name
    # DuoWave does not know is refused, so a newer Dexter cannot press past the door.
    PRESSES_NOTHING = frozenset({"list_windows", "position", "move", "require_keys"})

    def __init__(self, desktop, door, x11):
        self.own = desktop
        self.door = door
        self.x11 = x11
        self.left = self.right = False

    def __getattr__(self, name):
        if name not in Guarded.PRESSES_NOTHING:
            raise AttributeError(f"DuoWave does not know what {name} presses")
        return getattr(self.own, name)

    def display_rects(self):
        rects = self.own.display_rects()
        return main_first(rects) if self.x11 else rects

    def ask_for(self, point):
        # On Windows Dexter counts in points of each display, and Windows in pixels.
        layout = getattr(self.own, "layout", None)
        at = layout().to_physical(point) if callable(layout) else (point.x, point.y)
        self.door.may(press="mouse", at=[int(at[0]), int(at[1])])

    def click(self, at, button, count, stopped):
        # The pointer first: what shows itself only under it is there to be read.
        self.own.move(at, stopped)
        if not stopped.is_set():
            self.ask_for(at)
            self.own.click(at, button, count, stopped)

    def drag(self, start, end, stopped):
        self.own.move(start, stopped)
        if not stopped.is_set():
            self.ask_for(start)
            self.own.drag(start, end, stopped)

    def press_keys(self, keys, stopped):
        if stopped.is_set():
            return
        self.door.may(press="keys", keys=list(keys))
        try:
            self.own.press_keys(keys, stopped)
        finally:
            self.door.tell("pressed")

    def type_text(self, text, stopped):
        # The planner has no such action (session.rs, `planner_schema`): DuoWave types, and never into a password field.
        raise HeldPress("DuoWave types the text itself: call type_text")

    def apply(self, command):
        # The model's own mouse, many times a second: a question only where a button goes down.
        if (command.left_down and not self.left) or (command.right_down and not self.right):
            self.own.apply(replace(command, left_down=self.left, right_down=self.right, scroll_ticks=0))
            self.ask_for(command.position)
        self.own.apply(command)
        self.left, self.right = command.left_down, command.right_down

    def release_all(self):
        self.left = self.right = False
        self.own.release_all()


if sys.platform == "darwin":
    _pid = os.environ.get("DUOWAVE_HIDDEN_PID", "")
    if _pid.isdigit():
        import dexter_adapter_mac

        _init = dexter_adapter_mac.MacAdapter.__init__

        def _hiding(self, hidden_app_pid=None):
            _init(self, int(_pid) if hidden_app_pid is None else hidden_app_pid)

        dexter_adapter_mac.MacAdapter.__init__ = _hiding
else:
    from dexter_mcp import adapters

    if sys.platform == "win32":
        # Dexter loads these at its first `act`, while the MCP waits for its input: on Windows a library that asks about
        # the input as it loads would wait for that to end (launcher.py).
        import dexter_adapter_windows  # noqa: F401

    # Without a door there is nobody to ask, and Dexter does not start. The key is not for the programs Dexter starts.
    try:
        _door = Door(os.environ.pop("DUOWAVE_DOOR"), os.environ.pop("DUOWAVE_DOOR_KEY"))
    except OSError as error:
        sys.exit(f"DuoWave's door is closed: {error}")  # session.rs, `NO_DOOR`
    _make = adapters.make_adapter

    def _guarding(kind, importer, tokens):
        adapter = _make(kind, importer, tokens)
        plain = adapter.desktop
        adapter.desktop = lambda: Guarded(plain(), _door, getattr(kind, "value", kind) == "x11")
        return adapter

    adapters.make_adapter = _guarding

sys.argv[0] = "dexter_mcp"
runpy.run_module("dexter_mcp", run_name="__main__", alter_sys=True)

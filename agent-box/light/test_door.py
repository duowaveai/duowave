#!/usr/bin/env python3
"""door.py against a pretend `freehand` (docs/plans/own-agent/light-box-build.md, stage 7): FreeHand's events become
DuoWave's chunks and steps, its tokens a last `usage`, words after an answer go on in the same session, a quiet task
keeps the stream alive, and a client that leaves kills the task's processes.

    python3 -I agent-box/light/test_door.py
"""
from __future__ import annotations

import http.client
import importlib.util
import json
import os
import sys
import tempfile
import threading
import time
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent

# The pretend FreeHand: its argv and task into log.jsonl, then the events its task asks for.
FAKE = r'''#!/usr/bin/env python3
import json, os, sys, time
task = sys.stdin.read()
log = os.path.join(os.environ["FAKE_LOG_DIR"], "log.jsonl")
with open(log, "a") as out:
    out.write(json.dumps({"argv": sys.argv[1:], "task": task}) + "\n")
session = sys.argv[sys.argv.index("--resume") + 1] if "--resume" in sys.argv else "s-%d" % os.getpid()
runs = 2 if "--resume" in sys.argv else 1  # FreeHand's usage is the session's total
def say(event):
    print(json.dumps(event), flush=True)
say({"type": "session", "id": session})
if "quiet" in task:
    with open(os.path.join(os.environ["FAKE_LOG_DIR"], "pid"), "w") as out:
        out.write(str(os.getpid()))
    time.sleep(float(os.environ.get("FAKE_QUIET", "1")))
say({"type": "tool_start", "name": "bash", "args": {"command": "ls   -la\n/opt"}})
say({"type": "text", "delta": "Готово. "})
say({"type": "text", "delta": "Нашёл два файла."})
say({"type": "result", "status": "done", "summary": "two files",
     "usage": {"input_tokens": 1200 * runs, "output_tokens": 80 * runs, "cached_tokens": 0}})
'''


def load_door(home: Path):
    os.environ["HOME"] = str(home)
    os.environ["FREEHAND_HOME"] = str(home / ".freehand")
    spec = importlib.util.spec_from_file_location("door", HERE / "door.py")
    door = importlib.util.module_from_spec(spec)
    assert spec.loader
    spec.loader.exec_module(door)
    return door


class DoorTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.dir = tempfile.TemporaryDirectory()
        root = Path(cls.dir.name)
        bin_dir = root / "bin"
        bin_dir.mkdir()
        fake = bin_dir / "freehand"
        fake.write_text(FAKE.replace("/usr/bin/env python3", sys.executable, 1))
        fake.chmod(0o755)
        os.environ["PATH"] = f"{bin_dir}{os.pathsep}{os.environ['PATH']}"
        os.environ["FAKE_LOG_DIR"] = str(root)
        cls.root = root
        cls.door = load_door(root / "home")
        cls.door.Door.key = "the-key"
        cls.door.prepare()
        cls.server = ThreadingHTTPServer(("127.0.0.1", 0), cls.door.Door)
        cls.server.daemon_threads = True
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.shutdown()
        cls.dir.cleanup()

    def setUp(self) -> None:
        (self.root / "log.jsonl").unlink(missing_ok=True)
        self.door.KEEPALIVE = 10.0
        os.environ["FAKE_QUIET"] = "1"

    def ask(self, messages: list[dict], key: str = "the-key") -> tuple[int, str]:
        connection = http.client.HTTPConnection("127.0.0.1", self.server.server_address[1], timeout=20)
        body = json.dumps({"model": "freehand", "stream": True, "messages": messages})
        connection.request("POST", "/v1/chat/completions", body,
                           {"Authorization": f"Bearer {key}", "Content-Type": "application/json"})
        answer = connection.getresponse()
        try:
            return answer.status, answer.read().decode()
        finally:
            connection.close()

    def log(self) -> list[dict]:
        return [json.loads(line) for line in (self.root / "log.jsonl").read_text().splitlines()]

    @staticmethod
    def events(stream: str) -> list[dict | str]:
        found: list[dict | str] = []
        for line in stream.splitlines():
            if line.startswith("data: "):
                data = line[len("data: "):]
                found.append(data if data == "[DONE]" else json.loads(data))
        return found

    def test_duowaves_time_of_a_call_is_freehands_command_time(self) -> None:
        config = Path(os.environ["FREEHAND_HOME"]) / "config.json"
        self.door.prepare({"DUOWAVE_CALL_S": "320"})
        written = json.loads(config.read_text())
        self.assertEqual(written["bash_timeout_s"], 320, "a question's call ends inside the command running it")
        self.assertEqual(written["mcp_servers"]["duowave"], {"url": "http://127.0.0.1:7781/mcp/home"})
        # A DuoWave that says no time (or nonsense) changes nothing of FreeHand's own.
        written["bash_timeout_s"] = 77
        config.write_text(json.dumps(written))
        for found in ({}, {"DUOWAVE_CALL_S": "soon"}, {"DUOWAVE_CALL_S": "0"}):
            self.door.prepare(found)
            self.assertEqual(json.loads(config.read_text())["bash_timeout_s"], 77, found)

    def test_a_wrong_key_is_refused(self) -> None:
        status, _ = self.ask([{"role": "user", "content": "привет"}], key="nope")
        self.assertEqual(status, 401)

    def test_events_become_chunks_steps_and_usage_and_words_after_go_on_in_the_session(self) -> None:
        note = {"role": "system", "content": "DuoWave's note. Its id in DuoWave is dw-1a2b."}
        first = [note, {"role": "user", "content": "найди файлы"}]
        status, stream = self.ask(first)
        self.assertEqual(status, 200)
        events = self.events(stream)
        text = "".join(e["choices"][0]["delta"]["content"] for e in events
                       if isinstance(e, dict) and e.get("choices"))
        self.assertEqual(text, "Готово. Нашёл два файла.")
        steps = [e for e in events if isinstance(e, dict) and "toolCallId" in e]
        self.assertEqual(steps[0]["label"], "bash: ls -la /opt")
        usage = [e["usage"] for e in events if isinstance(e, dict) and "usage" in e]
        self.assertEqual(usage, [{"prompt_tokens": 1200, "completion_tokens": 80, "total_tokens": 1280}])
        self.assertEqual(events[-1], "[DONE]")
        run = self.log()[-1]
        self.assertNotIn("--resume", run["argv"])
        self.assertIn("найди файлы", run["task"])
        self.assertIn("dw-1a2b", run["task"], "DuoWave's note goes with a new session")

        # DuoWave sends the talk again with its answer (trimmed) and the person's next words, the note changed: a
        # follow-up is a task of its own, with its own id.
        later = [{"role": "system", "content": "Another note. Its id in DuoWave is dw-3c4d."}, first[1],
                 {"role": "assistant", "content": "  Готово. Нашёл два файла.\n"},
                 {"role": "user", "content": "а скрытые?"}]
        _, stream = self.ask(later)
        usage = [e["usage"] for e in self.events(stream) if isinstance(e, dict) and "usage" in e]
        self.assertEqual(usage, [{"prompt_tokens": 1200, "completion_tokens": 80, "total_tokens": 1280}],
                         "the pretend session's total grew by the same: this run's own")
        again = self.log()[-1]
        session = again["argv"][again["argv"].index("--resume") + 1]
        self.assertTrue(session.startswith("s-"))
        self.assertTrue(again["task"].endswith("\n\nа скрытые?"), again["task"])
        self.assertIn("dw-3c4d", again["task"], "the session hears this task's note, its id with it")
        self.assertNotIn("найди файлы", again["task"], "the talk before is the session's own, not sent again")
        self.assertNotIn("--provider", again["argv"], "a resumed session keeps its own provider")

        # A talk no session answered starts a new one with the whole talk.
        other = [first[1], {"role": "assistant", "content": "другой ответ"}, {"role": "user", "content": "ещё"}]
        self.ask(other)
        self.assertNotIn("--resume", self.log()[-1]["argv"])

    def test_a_quiet_task_keeps_the_stream_alive(self) -> None:
        self.door.KEEPALIVE = 0.2
        os.environ["FAKE_QUIET"] = "1"
        _, stream = self.ask([{"role": "user", "content": "quiet task"}])
        self.assertIn(": keepalive", stream)
        self.assertEqual(self.events(stream)[-1], "[DONE]")

    def test_a_client_that_leaves_kills_the_task(self) -> None:
        self.door.KEEPALIVE = 0.2
        os.environ["FAKE_QUIET"] = "30"
        pid_file = self.root / "pid"
        pid_file.unlink(missing_ok=True)
        connection = http.client.HTTPConnection("127.0.0.1", self.server.server_address[1], timeout=20)
        body = json.dumps({"stream": True, "messages": [{"role": "user", "content": "quiet and long"}]})
        connection.request("POST", "/v1/chat/completions", body, {"Authorization": "Bearer the-key"})
        connection.getresponse()
        until = time.monotonic() + 10
        while not pid_file.exists() and time.monotonic() < until:
            time.sleep(0.05)
        pid = int(pid_file.read_text())
        connection.sock.close()
        connection.close()
        until = time.monotonic() + 10
        while time.monotonic() < until:
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.1)
        self.fail("FreeHand still runs after the client left")


if __name__ == "__main__":
    unittest.main(verbosity=2)

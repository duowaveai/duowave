#!/usr/bin/env python3
"""The light box's door (docs/plans/own-agent/light-box.md): FreeHand behind an OpenAI-compatible chat, the way DuoWave
gives every agent its tasks (crates/duowave-apps/src/mcp/agent_link.rs). Standard library only.

- `GET /v1/models`: the door is up. `POST /v1/chat/completions` with `stream: true`: one task.
- A task runs `freehand -p - --json` with the conversation as its task text. Its `text` deltas are the answer's chunks,
  each `tool_start` a step (an event with `toolCallId`, as DuoWave reads a tool at work), `result` the end, with its
  tokens in a last chunk's `usage`.
- Words after an answer (the same talk with one more message) go on in the same FreeHand session (`--resume`), with
  DuoWave's notes of that request (a follow-up is a task of its own, with its own id): the door keeps which session
  answered which talk (`sessions.json` in FreeHand's home).
- With nothing to send for 10 s, a `: keepalive` line: DuoWave ends a work it hears nothing from for 15 minutes.
- The model is DuoWave's door at 127.0.0.1:7781 (the machine's line), DuoWave's home line its MCP server.
- Every request carries the key DuoWave made (`API_SERVER_KEY` in /etc/duowave/.env, written by DuoWave).
- A call of DuoWave's home line may run as long as DuoWave says (`DUOWAVE_CALL_S` in the same .env): FreeHand reaches
  the line from bash, so it becomes FreeHand's `bash_timeout_s`, and the line's waits are made for the same number
  (crates/duowave-apps/src/mcp/home_line.rs, `AGENT_CALL`).
- A client that leaves («Стоп») ends the task: FreeHand's process group is killed.
"""
from __future__ import annotations

import hashlib
import json
import os
import queue
import signal
import subprocess
import threading
import time
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

DOOR = "http://127.0.0.1:7781"
MODEL = "duowave/smart"
HOME = Path(os.environ.get("HOME", "/opt/data"))
WORKDIR = HOME / "DuoWave" / "Agent"
FREEHAND_HOME = Path(os.environ.get("FREEHAND_HOME", str(HOME / ".freehand")))
NAME = "freehand"
STEP_MAX = 120
KEEPALIVE = 10.0
SESSIONS_KEPT = 200
SESSIONS_LOCK = threading.Lock()
# FreeHand's `usage` is the whole session's: a resumed run's own tokens are the difference from its last total.
USAGE_SEEN: dict[str, tuple[int, int]] = {}


def settings() -> dict[str, str]:
    """DuoWave's settings for the agent: the managed .env the machine's init copied in."""
    found: dict[str, str] = {}
    for path in (Path("/etc/duowave/.env"),):
        try:
            lines = path.read_text().splitlines()
        except OSError:
            continue
        for line in lines:
            if "=" in line and not line.lstrip().startswith("#"):
                key, value = line.split("=", 1)
                found[key.strip()] = value.strip()
    return found


def prepare(found: dict[str, str] | None = None) -> None:
    """FreeHand's own settings: DuoWave's home line and the Workshop's bench as its MCP servers, as Hermes has them
    (docs/plans/agent-first.md, §7). The door opens the bench only while the agent's key may build. Kept in its home,
    which DuoWave shares.

    A command runs for DuoWave's time of a call (`DUOWAVE_CALL_S`, `found` from `settings()`) when the model does not
    say: the agent calls the line with `freehand mcp call …`, and a question's call waits on the person within that
    time. Cut sooner, the agent asked the same question again (the re-check of 11.12, N38). A DuoWave that says no time
    leaves FreeHand's own."""
    FREEHAND_HOME.mkdir(parents=True, exist_ok=True)
    WORKDIR.mkdir(parents=True, exist_ok=True)
    path = FREEHAND_HOME / "config.json"
    try:
        config = json.loads(path.read_text())
    except (OSError, ValueError):
        config = {}
    servers = config.get("mcp_servers") if isinstance(config.get("mcp_servers"), dict) else {}
    servers["duowave"] = {"url": f"{DOOR}/mcp/home"}
    servers["workshop"] = {"url": f"{DOOR}/mcp/workshop"}
    config["mcp_servers"] = servers
    call = (found or {}).get("DUOWAVE_CALL_S", "")
    if call.isdigit() and int(call) > 0:
        config["bash_timeout_s"] = int(call)
    path.write_text(json.dumps(config, indent=2) + "\n")


def task_text(messages: list[dict]) -> str:
    """The conversation as one task: DuoWave's notes, the earlier talk, then the newest request."""
    notes = [words(m) for m in messages if m.get("role") == "system"]
    talk = [m for m in messages if m.get("role") in ("user", "assistant")]
    if not talk:
        return "\n\n".join(notes)
    last = words(talk[-1])
    parts = []
    if notes:
        parts.append("DuoWave's notes for this task:\n" + "\n\n".join(notes))
    if len(talk) > 1:
        earlier = "\n".join(f"{m['role']}: {words(m)}" for m in talk[:-1])
        parts.append("The talk so far:\n" + earlier)
    parts.append(last)
    return "\n\n".join(parts)


def words(message: dict) -> str:
    content = message.get("content")
    if isinstance(content, list):
        return "\n".join(part.get("text", "") for part in content if isinstance(part, dict))
    return str(content or "")


def talk_key(talk: list[dict]) -> str:
    """A talk's mark, DuoWave's notes left out (they change with the rights): the same talk, the same mark."""
    text = json.dumps([[m.get("role"), " ".join(words(m).split())] for m in talk], ensure_ascii=False)
    return hashlib.sha256(text.encode()).hexdigest()


def sessions_file() -> Path:
    return FREEHAND_HOME / "duowave-sessions.json"


def read_sessions() -> dict[str, str]:
    try:
        kept = json.loads(sessions_file().read_text())
    except (OSError, ValueError):
        return {}
    return kept if isinstance(kept, dict) else {}


def session_for(messages: list[dict]) -> tuple[str | None, str]:
    """The FreeHand session to go on in, and the text to give it: DuoWave's notes of this request and the newest message
    when the talk before it is one a session answered, else the whole conversation for a new session.

    Words after an answer are often a new task in DuoWave with its own id (a follow-up of an ended one): the session
    knows only the notes of its first task, so without this request's notes the agent called DuoWave's tools with the
    ended task's id and was refused (the re-check of 11.12, N41: «Карточка уже не показывается — задача в DuoWave
    закрылась»). The notes go again each time: they are the task's id, its language and its rules now."""
    talk = [m for m in messages if m.get("role") in ("user", "assistant")]
    if len(talk) >= 3 and talk[-1].get("role") == "user":
        with SESSIONS_LOCK:
            found = read_sessions().get(talk_key(talk[:-1]))
        if found:
            notes = [words(m) for m in messages if m.get("role") == "system"]
            if not notes:
                return found, words(talk[-1])
            head = "DuoWave's notes for this task (they replace the earlier ones):\n" + "\n\n".join(notes)
            return found, head + "\n\n" + words(talk[-1])
    return None, task_text(messages)


def keep_session(messages: list[dict], answer: str, session: str) -> None:
    """The session that answered: the talk with its answer, as DuoWave will send it back with more words."""
    talk = [m for m in messages if m.get("role") in ("user", "assistant")]
    talk.append({"role": "assistant", "content": answer.strip()})
    with SESSIONS_LOCK:
        kept = read_sessions()
        kept[talk_key(talk)] = session
        while len(kept) > SESSIONS_KEPT:
            kept.pop(next(iter(kept)))
        try:
            sessions_file().write_text(json.dumps(kept))
        except OSError as error:
            print(f"[door] the session is not kept: {error}", flush=True)


def usage_of(usage: object, session: str | None = None) -> dict | None:
    """FreeHand's tokens as OpenAI's `usage`: this run's, the session's total less the one seen at its last run."""
    if not isinstance(usage, dict):
        return None
    prompt = int(usage.get("input_tokens") or 0)
    completion = int(usage.get("output_tokens") or 0)
    if session:
        with SESSIONS_LOCK:
            before = USAGE_SEEN.get(session, (0, 0))
            USAGE_SEEN[session] = (prompt, completion)
        if prompt >= before[0] and completion >= before[1]:
            prompt, completion = prompt - before[0], completion - before[1]
    if not prompt and not completion:
        return None
    return {"prompt_tokens": prompt, "completion_tokens": completion, "total_tokens": prompt + completion}


def argv_for(session: str | None) -> list[str]:
    """FreeHand's command: a new session on DuoWave's model, or the one to go on in (its provider is its own)."""
    argv = ["freehand", "-p", "-", "--json"]
    if session:
        return argv + ["--resume", session]
    return argv + ["--provider", "openai-chat", "--api-base", f"{DOOR}/agent/v1", "--model", MODEL,
                   "--api-key-env", "DUOWAVE_MODEL_KEY"]


class Door(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    key = ""

    def handle(self) -> None:
        try:
            super().handle()
        except (BrokenPipeError, ConnectionResetError):
            pass  # the client left between two requests: nothing to answer

    def log_message(self, format: str, *args) -> None:  # noqa: A002 - the base class's name
        print("[door] " + (format % args), flush=True)

    def allowed(self) -> bool:
        if self.headers.get("Authorization", "") == f"Bearer {Door.key}" and Door.key:
            return True
        self.answer(401, {"error": {"message": "wrong key"}})
        return False

    def answer(self, status: int, body: dict) -> None:
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self) -> None:  # noqa: N802 - the base class's name
        if self.path.rstrip("/") != "/v1/models":
            return self.answer(404, {"error": {"message": "not here"}})
        if self.allowed():
            self.answer(200, {"object": "list", "data": [{"id": NAME, "object": "model", "owned_by": "duowave"}]})

    def do_POST(self) -> None:  # noqa: N802 - the base class's name
        if self.path.rstrip("/") != "/v1/chat/completions":
            return self.answer(404, {"error": {"message": "not here"}})
        if not self.allowed():
            return
        try:
            body = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        except ValueError:
            return self.answer(400, {"error": {"message": "not JSON"}})
        messages = body.get("messages") or []
        if not messages:
            # DuoWave's check: an empty chat runs no turn.
            return self.answer(200, {"id": "check", "object": "chat.completion", "model": NAME,
                                     "choices": [{"index": 0, "message": {"role": "assistant", "content": ""},
                                                  "finish_reason": "stop"}]})
        if body.get("stream") is False:
            return self.answer(400, {"error": {"message": "only stream: true"}})
        self.run_task(messages)

    def send_event(self, data: dict | str, event: str | None = None) -> None:
        text = data if isinstance(data, str) else json.dumps(data)
        lines = (f"event: {event}\n" if event else "") + f"data: {text}\n\n"
        chunk = lines.encode()
        self.wfile.write(f"{len(chunk):x}\r\n".encode() + chunk + b"\r\n")
        self.wfile.flush()

    def chunk(self, run: str, content: str) -> None:
        self.send_event({"id": run, "object": "chat.completion.chunk", "model": NAME, "created": int(time.time()),
                         "choices": [{"index": 0, "delta": {"content": content}, "finish_reason": None}]})

    def keepalive(self) -> None:
        chunk = b": keepalive\n\n"
        self.wfile.write(f"{len(chunk):x}\r\n".encode() + chunk + b"\r\n")
        self.wfile.flush()

    def run_task(self, messages: list[dict]) -> None:
        run = "chatcmpl-" + uuid.uuid4().hex[:12]
        session, task = session_for(messages)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Cache-Control", "no-cache")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        env = dict(os.environ, DUOWAVE_MODEL_KEY="duowave")
        started = time.monotonic()
        proc = subprocess.Popen(argv_for(session), cwd=WORKDIR, env=env, stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True, text=True)
        assert proc.stdin and proc.stdout and proc.stderr
        proc.stdin.write(task)
        proc.stdin.close()
        errors: list[str] = []
        reading_errors = threading.Thread(target=lambda: errors.extend(proc.stderr), daemon=True)
        reading_errors.start()
        lines: queue.Queue[str | None] = queue.Queue()

        def read() -> None:
            for line in proc.stdout:
                lines.put(line)
            lines.put(None)

        threading.Thread(target=read, daemon=True).start()
        said: list[str] = []
        answered_by = session
        try:
            while True:
                try:
                    line = lines.get(timeout=KEEPALIVE)
                except queue.Empty:
                    self.keepalive()
                    continue
                if line is None:
                    break
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                kind = event.get("type")
                if kind == "session" and event.get("id"):
                    answered_by = str(event["id"])
                elif kind == "text" and event.get("delta"):
                    said.append(event["delta"])
                    self.chunk(run, event["delta"])
                elif kind == "tool_start":
                    args = event.get("args") or {}
                    command = args.get("command") if isinstance(args, dict) else None
                    label = f"{event.get('name', 'bash')}: {command or ''}".strip().rstrip(":")
                    self.send_event({"toolCallId": uuid.uuid4().hex[:8], "status": "running",
                                     "label": " ".join(label.split())[:STEP_MAX]})
                elif kind == "result":
                    if event.get("status") == "error":
                        self.send_event({"error": {"message": str(event.get("summary") or "the task failed")}})
                    elif not said and event.get("summary"):
                        said.append(str(event["summary"]))
                        self.chunk(run, str(event["summary"]))
                    usage = usage_of(event.get("usage"), answered_by)
                    if usage:
                        self.send_event({"id": run, "object": "chat.completion.chunk", "model": NAME,
                                         "created": int(time.time()), "choices": [], "usage": usage})
                    print(f"[door] {run} {event.get('status')} in {time.monotonic() - started:.0f} s, "
                          f"session {answered_by}, usage {event.get('usage')}", flush=True)
                    if event.get("status") != "error" and answered_by and said:
                        keep_session(messages, "".join(said), answered_by)
            proc.wait()
            if proc.returncode not in (0, None) and not said:
                tail = "".join(errors[-5:]).strip()[-400:]
                self.send_event({"error": {"message": tail or f"freehand ended with {proc.returncode}"}})
            self.send_event("[DONE]")
            self.wfile.write(b"0\r\n\r\n")
            self.wfile.flush()
        except (BrokenPipeError, ConnectionResetError):
            print(f"[door] {run}: the client left, the task stops", flush=True)
        finally:
            if proc.poll() is None:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait()
            reading_errors.join(timeout=2)
            for pipe in (proc.stdout, proc.stderr):
                pipe.close()


def main() -> None:
    found = settings()
    Door.key = found.get("API_SERVER_KEY", "")
    if not Door.key:
        print("[door] no API_SERVER_KEY: every request is refused", flush=True)
    prepare(found)
    host = found.get("API_SERVER_HOST", "127.0.0.1")
    port = int(found.get("API_SERVER_PORT", "8642"))
    server = ThreadingHTTPServer((host, port), Door)
    server.daemon_threads = True
    print(f"[door] FreeHand's door at {host}:{port}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""A sample ear for a DuoWave hub (docs/ear.md): sends a sound file as if it came from a microphone, prints what
the hub answers. Python 3, standard library only.

  DUOWAVE_KEY=vgw_... python3 ear.py http://hub.local:3000 phrase.wav          # dictation: the words
  DUOWAVE_KEY=vgw_... python3 ear.py http://hub.local:3000 phrase.wav --talk   # a talk: the hub answers

The file is a WAV of 16 kHz, mono, 16 bits. Python 3.8 or later.
"""
import http.client
import json
import os
import sys
import threading
import time
import wave
from urllib.parse import urlsplit

PIECE = 3200  # bytes in one piece of sound: 0.1 s of 16 kHz mono 16-bit
# A second of the faintest sound, as a microphone gives before the person speaks: the hub measures the room on it.
QUIET = b"\x01\x00\xff\xff" * 8000


def connect(url):
    parts = urlsplit(url)
    kind = http.client.HTTPSConnection if parts.scheme == "https" else http.client.HTTPConnection
    return kind(parts.netloc, timeout=90)


def ask(url, key, method, path, body=None):
    """One small request about the ear: play, played, press, DELETE."""
    conn = connect(url)
    headers = {"Authorization": "Bearer " + key, "Content-Type": "application/json"}
    conn.request(method, "/api/v1/listen/live" + path, body and json.dumps(body), headers)
    answer = conn.getresponse()
    data = answer.read()
    conn.close()
    return answer.status, data


def microphone(sock, sound, stop):
    """The file, then silence, in real time: a hub takes a talk whose sound stops for 10 s as gone."""
    try:
        start, sent = time.monotonic(), 0
        while not stop.is_set():
            piece = sound[sent:sent + PIECE].ljust(PIECE, b"\0")
            sock.sendall(b"%x\r\n%s\r\n" % (len(piece), piece))
            sent += PIECE
            time.sleep(max(0.0, start + sent / 32000 - time.monotonic()))
        sock.sendall(b"0\r\n\r\n")
    except OSError:
        pass  # the hub closed the stream first


def speaker(url, key, ear, play):
    """Fetches the sound, "plays" it for its length and says so."""
    status, wav = ask(url, key, "GET", "/%s/play/%s" % (ear, play["id"]))
    print("# sound %s: %d, %d bytes of WAV" % (play["id"], status, len(wav)), flush=True)
    time.sleep(play["ms"] / 1000)
    ask(url, key, "POST", "/%s/played" % ear, {"id": play["id"], "end": True})


def main():
    sys.stdout.reconfigure(encoding="utf-8")  # the hub's words are in the home's language
    args = [a for a in sys.argv[1:] if a != "--talk"]
    talk, key = "--talk" in sys.argv, os.environ.get("DUOWAVE_KEY", "")
    if len(args) != 2 or not key:
        sys.exit(__doc__)
    url, path = args
    with wave.open(path, "rb") as file:
        if (file.getframerate(), file.getnchannels(), file.getsampwidth()) != (16000, 1, 2):
            sys.exit("the file must be 16 kHz mono 16-bit")
        sound = QUIET + file.readframes(file.getnframes())

    conn = connect(url)
    conn.putrequest("POST", "/api/v1/listen/live?mode=%s&format=pcm&echo=0" % ("talk" if talk else "dictate"))
    conn.putheader("Authorization", "Bearer " + key)
    conn.putheader("Content-Type", "application/octet-stream")
    conn.putheader("Transfer-Encoding", "chunked")
    conn.endheaders()
    stop = threading.Event()
    threading.Thread(target=microphone, args=(conn.sock, sound, stop), daemon=True).start()
    answer = conn.getresponse()
    if answer.status != 200:
        sys.exit("%d %s" % (answer.status, answer.read().decode()))

    ear, answered, asked = None, False, False
    while line := answer.readline():
        event = json.loads(line)
        print(line.decode().rstrip(), flush=True)
        ear = event.get("ear", ear)
        if event.get("silence"):
            stop.set()  # the hub has the whole thought: stop recording
        if event.get("final") or "error" in event or "end" in event:
            break
        if "play" in event:
            threading.Thread(target=speaker, args=(url, key, ear, event["play"]), daemon=True).start()
        answered = answered or "line" in event
        # This sample says one thing: once it was answered and the hub listens again, it ends the talk.
        if answered and not asked and event.get("state") == "window":
            asked = True
            ask(url, key, "DELETE", "/" + ear)
    stop.set()


if __name__ == "__main__":
    main()

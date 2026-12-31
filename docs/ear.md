# How to make an ear

Version 1, 30 December 2026. This page describes the code it is committed with. `gateway/tests/ear.rs` runs the
exchange below against a hub and runs the sample client, so a change in the code shows there.

An ear is any device with a microphone and a speaker: a phone, a watch, a small board. It sends sound to the hub. The
hub hears, thinks and speaks. The ear plays what comes back and shows what it likes. A sample client of about a
hundred lines: [examples/ear/ear.py](../examples/ear/ear.py).

No real device has been tried with this page, only a computer that sends a sound file. See
[What is not checked](#what-is-not-checked).

## Ways in

An ear talks to the hub over plain HTTP, or HTTPS where the hub has it, at the hub's address on the home network. The
hub answers to an IP address, a `.local` name or a name without a dot; another name must be listed in its
`ALLOWED_HOSTS`, else it answers 421.

It signs every request with an **access key** that has the right «Speak through the speaker» (`station.say`):

```
Authorization: Bearer vgw_<id>_<secret>
```

An admin makes the key in the panel (Settings → People and access → Access keys) or with
`POST /api/v1/api-keys` `{"name": "Kitchen ear", "grants": ["station.say"]}`. The secret is shown once. From outside
the home a key works only where the hub itself answers outside, never through DuoWave's relay.

A phone paired with the hub reaches the same requests through its own line, with no key, as its person. The line is
not part of this page.

**Who the ear is.** An ear with a key is not a person: it speaks for the home, with the rights the home gives a voice
at its speakers, and never as an admin. A spoken «yes» from it never allows a dangerous act: that question waits as a
card for a tap. **Give every ear its own key**: a key holds one talk at a time, and a second talk with the same key ends the
first (`{"end": "moved"}`). The small requests about an ear must use the key that opened it, else they answer 404.

## The request

```
POST /api/v1/listen/live?mode=dictate|talk&format=pcm|opus
```

| Query | Values | What it says |
|---|---|---|
| `mode` | `dictate`, `talk` | required. `dictate`: only the words come back. `talk`: the hub answers |
| `format` | `pcm`, `opus` | required, see below |
| `echo` | `0` (default), `1` | talk. `1`: the ear takes its own speaker out of what it records. Only then does the hub listen while its answer plays, so a person can speak over it (where the home allows that) |
| `aloud` | `1` (default), `0` | talk. `0`: answers come as text only |
| `voice` | `pcm`, `opus` | talk. The ear can play a live model's voice piece by piece, see [below](#a-live-models-voice). Leave it out and every sound comes whole |
| `part` | `touch` | talk with the computer's screen control. An ear leaves it out |

The **body** is the sound as it is recorded, in pieces of any size, for as long as the ear listens (chunked transfer,
or an HTTP/2 stream). It has no size limit.

- `pcm`: 16 kHz, mono, 16-bit little-endian.
- `opus`: 20 ms Opus packets of 16 kHz mono, each after its length in 2 bytes, big-endian. A length of 0 is a lost
  packet (20 ms of silence). A packet is at most 3828 bytes.

**Send from the moment the microphone opens**, before the person speaks. Each time the hub begins to listen, it takes
the first 160 ms of sound as the room's noise, and speech is what stands 12 dB above it. Words said in that first
instant are taken for the room, and the phrase may not be heard at all. Exact zeros do not count as sound: a
microphone behind a noise gate, or a file with no quiet before its words, meets this. In a talk, what comes while the
hub's «listening» tone sounds (under half a second) is not heard, so a person speaks after the tone.

The **answer** starts at once, while the body is still going up: `200`, `application/x-ndjson; charset=utf-8`, one
JSON object a line. Skip events and fields you do not know.

Refused before the stream starts, with a JSON body `{"code", "message", …}` (421 in plain text). The message is in the
home's language, so tell the cases apart by the status:

| Status | Why |
|---|---|
| 400 | `mode`, `format` or `part` is not one of the above |
| 401 | no key, or a key that does not work |
| 403 | the key lacks `station.say` |
| 409 | nothing can hear: speech recognition is off on the hub (or, for a talk, the hub takes no talk from an ear) |
| 421 | the hub does not answer to this host name |

The requests about an open ear are separate: with HTTP/1.1 they need a second connection while the stream is open.

## Dictation (`mode=dictate`)

The words of one thought, as they are said. Nothing else happens: the words go to no assistant, nothing is kept,
nothing is said aloud.

| Event | Meaning |
|---|---|
| `{"ear": "e-…"}` | first: the ear's id |
| `{"partial": "…"}` | the words so far; each replaces the one before |
| `{"silence": true}` | the hub ended the thought (a pause, a short word, the two minutes, nobody spoke): stop recording and end the body |
| `{"text": "…", "heard": "home" \| "cloud", "model": "…", "final": true}` | the thought; the stream ends. `heard` says where it was recognized; `model` may be absent |
| `{"error": "…"}` | recognition did not answer, or the sound does not read; the stream ends with no `final` |

- The person says «done»: end the body. The `final` comes with what was heard, without `silence`.
- The person cancels: `DELETE /api/v1/listen/live/{ear}`. Nothing more comes.
- The line breaks: nothing is kept.

Limits: nobody speaking for 6 s ends it; a thought is at most 2 minutes; 30 s without a byte while the thought goes on
ends the stream with no `final`; after 3 minutes the ear takes no more, and recognition has 60 s for the last words.

## Talk (`mode=talk`)

A talk is a session: the hub listens, answers, listens again, until it ends.

| Event | Meaning | What the ear does |
|---|---|---|
| `{"ear": "e-…"}` | first: the ear's id | keep it for the requests below |
| `{"state": "…"}` | `quiet`, `listening`, `recognizing`, `thinking`, `speaking`, `window`: it listens by itself for 12 s, with `"why"`: `session`, `question`, `work`, `ready`, `barge` | show it if it likes; keep sending sound whatever the state |
| `{"partial": "…"}` | the words so far; `""`: they came to nothing | show |
| `{"phrase": "…"}` | the words that went to the model | show as the person's line |
| `{"said": "…"}` | a line of the person's that a live model answers by itself | show |
| `{"line": "…", "aloud": true}` | the line of the answer said now | show |
| `{"line": "…", "aloud": false}` | a new line of an answer that is not said | show |
| `{"note": "…"}` | a line the hub says of itself | show |
| `{"went": "added" \| "queued" \| "stopped"}` | with `part=touch`: where the last phrase went | show |
| `{"problem": "…", "why": "…"}` | something did not work: `hearing`, `silent`, `thinking`, `voice`, `live`, `no_live`; `why` only with some | show |
| `{"live": {"service", "title"}}`, `{"live": null}` | a live model's call began or ended | show |
| `{"notice": {"title", "body"}}` | news, such as a finished work | show |
| `{"play": {"id": "p-1", "ms": 1200}}` | a sound to play, `ms` long | fetch it, play it, report it |
| `{"pause": true}`, `{"resume": true}` | a hub does not send them to an ear today | stop the player where it is; go on |
| `{"hush": true}` | silence now; or a short tone was fetched and never reported, 3 s after its end | stop, and drop every sound you hold. What stood behind a stuck tone comes again as `play`, with new ids |
| `{"voice": {"at", "sound"}}` | only with `voice=`, see below | |
| `{"end": "…"}` | the talk is over: `stopped` (the ear's `DELETE`, or stopped by words or a button), `moved` (the person talks elsewhere now), `quiet` (60 s with nothing said, up to 5 min while a work runs), `long` (a live call's hour), `off` (the hub cannot go on) | close |

A talk the ear ends itself, by ending its body or dropping the line, gets no `end` event. `moved` also comes when
someone presses the talk key on the hub's computer, unless another person is signed in there.

### Sounds

```
GET  /api/v1/listen/live/{ear}/play/{id}                        → 200, audio/wav
POST /api/v1/listen/live/{ear}/played  {"id": "p-1", "end": true}
```

A talk's sounds are its short tones (it listens, it heard you) and the lines of its answer. Each is a whole WAV file;
read its rate from the header. Play them in the order they come. Report each one once: `end: true` when it played to
the end, `false` when the person cut it. A sound not reported counts as played 10 s after its length, and is gone
(404). A short tone gets 3 s, so that it does not hold an answer back: see `hush`.

### Buttons

```
POST   /api/v1/listen/live/{ear}/press    the talk button
DELETE /api/v1/listen/live/{ear}          end the talk ({"end": "stopped"})
```

`press` does what the computer's talk key does: while the person speaks, the phrase ends now; while the hub thinks or
speaks, the answer stops and it listens; otherwise it listens.

These answer `200` with `{"message": …, "code": 200}`, and `404` for an ear or a sound that is not there.

### A live model's voice

Where the home talks through a live model (off unless the home turns it on) and the request said `voice=`, the
model's voice comes piece by piece: `{"voice": {"at": <ms>, "sound": "<base64>"}}`. `pcm` pieces are 24 kHz mono
16-bit; `opus` pieces are Opus packets, each after its 2-byte length, as above. `at` is where the piece stands in the
call's voice. The ear tells the hub when it starts to sound from a place and when it falls silent:

```
POST /api/v1/listen/live/{ear}/voice  {"at": 5200, "sounds": true}
```

On `hush`, drop all of it. An ear that does not need this leaves `voice` out and gets every sound by `play`.

## What an ear must do, and must not

It must:

- read the answer while it sends;
- in a talk, send sound all the time, silence too, about every 100 ms: after 10 s without a byte the hub takes the ear
  as gone and ends the talk;
- send from the moment the microphone opens, at the pace it records;
- report `played` for every sound;
- drop every sound it holds on `hush`;
- have its own key.

It must not:

- say `echo=1` unless it really removes its own speaker from the microphone: the hub would hear itself;
- tell cases apart by the words of an error or of a line: they are in the home's language;
- count on a spoken «yes» to do something dangerous.

## What is not checked

Checked against a running hub with stand-ins for recognition, the model and the voice: the key sign-in, dictation with
`pcm` and `opus`, a talk with `pcm`, `play`, `played`, `press`, `DELETE`, a second talk with the same key, the
refusals.

Not checked: any real device with a microphone and a speaker, echo cancelling and speaking over the answer, a talk
with `opus`, a live model's voice, `part=touch`, HTTPS, and reaching the hub from outside the home.

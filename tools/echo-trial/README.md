# echo-trial

A trial of software echo cancellers for the computer's ear. The question, the numbers and what follows from them are in
docs/plans/echo-canceller.md. Nothing in DuoWave depends on this crate; it is a
project of its own outside the workspace, and its `target` can be deleted at any time.

It takes two crates and puts each behind the shape of `EchoCanceller` in `crates/duowave-meetings/src/echo.rs`:

- `sonora` 0.3.0, BSD-3-Clause;
- `aec3` 0.5.0, MIT or BSD-3-Clause.

No sound is in git. `prepare.sh` puts it into a folder outside the repository: synthesized phrases of ours, people of
Common Voice (CC0) and the simulated rooms of OpenSLR 28 (Apache-2.0), all from folders that are on the disk already.

```
./prepare.sh <sound> <folder with *-ru.wav> <lab folder>
CARGO_INCREMENTAL=0 cargo build --release
target/release/echo-trial alone --sound <sound> --asr <program> --model <gguf>
target/release/echo-trial over  --sound <sound> --asr <program> --model <gguf>
target/release/echo-trial plain --sound <sound> --asr <program> --model <gguf>
target/release/echo-trial range --sound <sound>
target/release/echo-trial long  --sound <sound> --asr <program> --model <gguf>
target/release/echo-trial cost  --sound <sound>
target/release/echo-trial stops --sound <sound> --asr <program> --model <gguf>
```

- `alone`: only the computer speaks: the echo taken, our words still heard, how often the answer would pause itself;
- `over`: a person speaks over it: how much of the person is kept, by how loud they are against the echo;
- `plain`: no echo at all, with nothing playing or with headphones: what the canceller does to a person's voice;
- `range`: how far apart in time the reference and the echo may be;
- `long`: an answer of three minutes with the microphone and the loudspeaker on two clocks, its start against its end;
- `cost`: the time for 10 ms of sound on one thread, worth running on a quiet computer;
- `stops`: a stop is looked for before our own echo: how often a scrap of our answer is heard as one or as other words,
  with and without a voice asked for in it, and how many short stops of a person have a voice left. `./stops.sh <sound>
  <new folder>` makes the harder sound for it, an answer full of stop words, by the Mac's own `say`;
- `tune`, `trace`, `made`: the settings side by side, one case over time, the made sound as files to listen to.

`--asr` is any DuoWave program that knows `--asr-worker`: the trial starts a worker of its own and talks to it over
stdin and stdout, so a running app is not touched. Without `--asr` and `--model` our own words are not counted, and the
program says so.

The check by hand needs a person at the computer, a microphone and a loudspeaker, about three minutes:

```
./by-hand.sh <sound> <folder for the recording, outside git> <program> <gguf>
```

It asks for the microphone and the output by number, then plays our phrases twice: first nobody speaks, then a person
speaks over them. It says how much echo each canceller took, whether the answer would have paused itself, and which
words are left. `read-aloud-ru.txt` is a text to read in the second round, over and over; `by-hand judge` with
`--said read-aloud-ru.txt` then counts how much of it is kept. macOS asks once whether the terminal may use the microphone. Delete the recording's folder afterwards.

What each part does:

- `src/sound.rs`: the made echo (delay, clipping, two clocks, the room, the level);
- `src/cancel.rs`: the cancellers;
- `src/app.rs`: what the app would do with the sound: when it pauses its answer, what it makes of the words. Silero,
  the voices' model and the sense of a phrase are the app's own crates;
- `src/hear.rs`: the recognizer;
- `src/bin/by-hand.rs` and `by-hand.sh`: the check with a real loudspeaker and microphone. It plays aloud and records,
  so only a person at the computer starts it.

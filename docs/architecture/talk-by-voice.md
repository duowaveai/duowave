# Talk by voice: from the microphone to an act

How a phrase said to the computer or a phone is heard, whose voice it is, who decides what it asks for, and what stops
our own voice. As it stands on 26.12.2026. Written to come back to: the pictures first, then the rules, the switches,
the events, the code and how to check it.

What is only linked here, and described elsewhere:

- the speaker's own way in, the layers, recognition and speech: [voice-path.md](voice-path.md);
- the live lane and the agent's side of a phrase: [always-on.md](always-on.md), section 2;
- the talk layer, the works, Thinking behind the door: [talk.md](talk.md);
- the event log: [course.md](course.md).

The plans with the reasons and the measurements: voices-apart,
sense-decision-models, dangerous-yes,
continuous-talk-b9, call-sounds.

What the works say here when they are done, at what hour and on which device: voiced-results.

The diagrams are Mermaid: GitHub, Forgejo and most editors draw them.

## 1. The whole picture

```mermaid
flowchart TB
    mic["Microphone<br/>(our own sound is taken out: by the system or by the app)"]
    subgraph ear["The ear: duowave-ears, channel/"]
        direction TB
        end_["Pieces by pauses<br/>endpoint.rs"]
        hear["«Слух»: the words"]
        turn["Smart Turn: is the turn whole?"]
        voice["Whose voice?<br/>voices.rs, the model in duowave-hearing"]
        finished["«Чутьё» finished: is the thought over?"]
        over["Speaking over the answer<br/>Barge in mod.rs"]
        mouth["The mouth: our voice and sounds"]
    end
    door["The door: Phrase<br/>text, language, how opened, whose voice, what it was said over"]
    subgraph think["Thinking: duowave-brain"]
        direction TB
        switch["The switch: the place, screen or talk, plans one reading"]
        early["Before any model: a ringing timer, an app's question, an offer, a dangerous question"]
        act["An act on a work (aim)"]
        fast["Quick steps and the window"]
        reader["The reader"]
        face["The face: the talk's model"]
        first["«Сам или агенту»"]
    end
    sense["«Чутьё»: words → decision model → fast model"]
    works["Works, the agent, the screen"]
    log[("course_events, sense_journal")]

    mic --> end_
    end_ --> hear --> finished
    end_ --> turn --> finished
    end_ --> voice
    mic -- "while our voice sounds" --> over
    over -- "pause, go on, cut" --> mouth
    over -- "it cut the answer" --> end_
    finished --> door
    voice --> door
    door --> switch --> early --> act --> fast --> reader --> face
    switch --> first
    switch -.-> sense
    act -.-> sense
    first -.-> sense
    act --> works
    reader --> works
    first --> works
    face --> works
    face -- "say" --> mouth
    works -- "notices" --> mouth
    ear -.-> log
    think -.-> log
```

Three rules hold it together:

1. **The ear says what it heard and in whose voice. Thinking decides what to do with it.** The ear itself decides one
   thing: whether our own voice goes on.
2. **The cheapest sure answer wins.** Words of the language pack, then a decision model if the home has one, then the
   fast model. A step that is not sure passes the question on.
3. **Another's voice only takes away.** It never lets something through that the person's own voice would not. The
   voice is no password: `same` means «the voice this talk began with», not a person known by name.

## 2. One phrase, from sound to the door

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant E as Endpoint
    participant H as «Слух»
    participant T as Smart Turn
    participant V as Voices
    participant S as «Чутьё» finished
    participant D as Door

    P->>E: the key, the word, a session, or the open window
    E->>E: the room's noise, 8 windows of 20 ms
    loop each pause of 0.4 s
        E->>H: a piece of sound
        par beside it
            E->>T: how likely the turn is whole
        and
            E->>V: a print of the phrase so far
        end
        H-->>S: words
        S-->>E: how long to wait for more
    end
    E->>D: the thought is over: text, language, voice, how it was opened
```

**Heard while it is said.** A cloud with a line (Gemini, Soniox: `crates/duowave-speech/src/services/line.rs`)
gets a piece as it grows, from its first voice on. Its words show at once in the pill, in the phone's field and in a
dictation, and are settled soon after the pause (`crates/duowave-hearing/src/line.rs`, `Hear::line`). Words not settled
are only shown: «Чутьё» and the door get the piece as it was settled, and the waits below are the same. A line that
breaks, or takes over 3 s to settle, loses no word: the piece is recognized whole. What is said over the answer, and to
a speaker, goes by whole pieces.

**An app's word is heard twice.** The word's program hears a pattern in the sound, and other speech has it now and then.
When the word's package asks for it (`contributes.activators[].check`), the home's own recognition hears the same two
seconds with 0.3 s after them, then without (`crates/duowave-ears/src/channel/word.rs`). The ear opens at once and does
not wait for this. Text with nothing like the word closes it, with no sound and nothing sent. The two are compared by
their sound, because recognition writes a made-up name in many ways («Эй, Диви», «ADV»). The word stands when the check
cannot tell: recognition is in a cloud, failed, took over 3 s, or wrote in letters the comparison does not know. A press
of the key makes the listening the person's own. Each check is written as `talk.word`. A speaker's words are not checked.

**A word heard on a speaker** presses the speaker's own button (`wake_by_activator`, `crates/duowave-yandex-station`),
and the word's wait ends with the request the speaker begins. No request in 1.2 s: the button is pressed once more. A
speaker short of processor (`/proc/loadavg` over 1.5 for each core) begins late, so there the wait is 3 s: a second press
would cut the listening the first one began. After each wake the speaker opens one more connection, for the sound of the
word alone. Words and our own speech never go to that one (`SessionRegistry::newest`).

Over an answer, or while one is thought, the check comes first. The answer is paused, a third of a second as a rule and
1.5 s at most. The word was none: the answer goes on from where it was, and Thinking hears nothing of it. The word stands
or the check cannot tell: the answer stops, and the ear takes all that was said since the word. What was recognized over
the answer meanwhile waits for the verdict too. A stop or a press of the key ends it all at once.

How long the ear waits after a piece (`crates/duowave-sense/src/sense/thought.rs`):

| The piece | Wait |
|---|---|
| a short word as the first piece («да», «стоп») | none |
| a plain phrase | 0.8 s |
| ends on a word a thought does not end with («и», «чтобы») | 3.5 s; 0.8 s when Smart Turn is 0.85 sure the turn is whole |
| ends with «подожди», «дай подумать» | 20 s, and those words are no part of the phrase |

A thought is a minute long at most. A piece «Слух» failed on is asked again once; lost for good, the person hears that
they were not caught, and no half of a phrase goes.

**Languages.** The words are data, not code: `gateway/locales/sense/<code>.json` (14 languages) holds the lists
`thought` (short, hanging, wait), `window.close`, `steer` (stop, cancel, quiet, filler, nod, status, …), `call` (end,
bye). Russian and English are built in, the rest come signed from the catalog when the language is first heard or chosen.
A phrase's language is decided once (`locale::phrase::decide`: what «Слух» detected, the model's own, the letters, the home's) and
goes with the phrase. A language with no pack yet is asked by its letters' languages, then goes to the models.

## 3. Our own sound in the microphone

| Where | Who takes our sound out | Speaking over the answer |
|---|---|---|
| Mac app, the microphone «Как в системе» (any, a USB one too) | Apple's voice processing (`desktop/src-tauri/src/audio_port.rs`) | on |
| Mac app, a microphone chosen by name in DuoWave | the app itself (`duowave-hearing/src/echo/own.rs`), on from the start | on; with the switch off, by the key only |
| Phone as an ear | the phone; its app says whether (`Own::echo`) | on where it says so |
| Windows, Linux app | nobody until «Не слышать свой голос» is switched on, then the app itself: experimental there (`desktop/src-tauri/src/pc_port.rs`) | off; on with the switch |
| Speaker (station) | the device itself | the speaker's own wake word |

- `AudioPort::echo` is the one question the ear asks: nobody, the system or the app (`Echo`). A voice cuts the answer
  for the last two.
- **Our own canceller** is WebRTC's AEC3 in pure Rust (`sonora`), behind the trait `EchoCanceller` in
  `duowave-hearing/src/echo.rs`. The port tells it what it plays and when, and the microphone passes through it only while
  an answer sounds. In headphones, where no echo is found, it stands aside. How it was measured and built:
  echo-canceller.md.
- **After our own canceller an answer is paused by a voice, not by loudness.** Scraps of our speech stay, loud enough for
  the old rule, so Silero is asked too: speech in at least half of the last half second. A build with no Silero (a Mac on
  Intel) pauses for nothing there, and only the words heard stop the answer.
- **A scrap with no voice in it is looked at for a stop alone** (`Heard::scrap`). Other words in it stop nothing and are
  not written: they are what the recognizer makes of our own leftovers.
- **A microphone chosen by name stays with our canceller also when it is the system's own.** Apple's processing hears
  whatever the system's microphone is at the moment: with headphones plugged in it would go over to theirs, against the
  choice. Who wants Apple's processing, with its noise suppression, chooses «Как в системе».
- Call notes do without it yet: the others' words are dropped from «Вы» by the text.
- The check: if the ear hears three or more of our own words back, twice, with no echo check made, it stops listening
  over itself until it starts again (`hears_itself`), and the panel says so. The button «Проверить» settles it by hand.
- Telling the voices apart (section 4) needs no echo cancelling and works with any microphone.
- A canceller takes out only what we play. A TV stays, and it is told by the voice (section 4).

## 4. Whose voice

`crates/duowave-hearing/src/voices/`: ReDimNet B2, 10.6 MB inside the program, on `rten` (pure Rust), so it runs on
every computer with no download. A phrase becomes 192 numbers, and two prints of one voice point the same way.

```mermaid
flowchart TD
    p["A phrase of the talk"] --> own{"The person opened the microphone themself?<br/>the key, the word, the session's button"}
    own -- yes --> begin["Their own voice: it begins or feeds the talk's sample"]
    own -- "no, heard by itself" --> len{"A second of speech or more?"}
    len -- no --> unsure["unsure"]
    len -- yes --> like{"How alike the sample is it?"}
    like -- "above the upper line" --> same["same: kept beside the sample, if very close to the own phrases"]
    like -- between --> unsure
    like -- "below the lower line" --> other["other"]
```

The lines depend on the length (`LINES`):

| Speech | `other` below | `same` from |
|---|---|---|
| 1 s | 0.10 | 0.30 |
| 1.5 s | 0.18 | 0.32 |
| 2 s | 0.18 | 0.34 |
| 3 s | 0.23 | 0.35 |
| 5 s | 0.26 | 0.37 |

- The sample is in memory alone. It goes when the voice was not heard for ten minutes with no session on, when another
  person signs in, and when the switch is off. Nothing of a voice is written anywhere: the log has numbers only.
- What was only heard is kept apart from the person's own phrases. A sample that grew by everything close to it drifted
  to the TV.
- The verdict goes with the phrase: `Who::voice` at the door, `Origin::voice` in Thinking. It is not kept with a work.

### What another's voice may not do

| Where | What happens | Code |
|---|---|---|
| The open window | the reader reads first whether it is said to the home at all; no reader, it is let go | `talk/window.rs`, `talk/reader.rs` |
| «Сам или агенту» | not asked of it | `thinking/mod.rs`, `not_beside` |
| Words for a work | «Это к «…»?», and only a «да» adds them | `talk/work_tools.rs`, `ask_meant` |
| The screen's session | begins and changes nothing; «стоп» still stops | `talk/touch.rs` |
| A risky hand's question («Открыть дверь?») | neither «да» nor «нет»: it waits on | `thinking/fast.rs`, `Answer` |
| An app's question («Отправить Анне: …?») | the same | `thinking/mod.rs`, the turn's start |
| The face's offer («Поручить агенту?») | the same | `thinking/mod.rs`, before `aim::offer` |
| A dangerous question («Оплатить?») | a «да» does not count: `why` = `other_voice`; a «нет» counts once it is read as said to the home | `core/danger.rs` `counts_said`, `talk/allow.rs` |
| The answer that sounds | does not cut it, except for a stop | section 5 |
| Said while Thinking works | the person's phrase goes again without it | `channel/mod.rs`, `complete` |

A new place that takes a spoken «да» asks `phrase.who.voice` (or `origin.voice`) too. That is the one line easy to
forget: two of the places above were found only when the branches came together.

`unsure` is judged as before the voices were told apart. Most bare «да» are that: they are shorter than a second.

## 5. Speaking over the answer

`Barge` in `crates/duowave-ears/src/channel/mod.rs`. The order of the questions is the point of it: the stop first, the
echo second, the voice last.

```mermaid
stateDiagram-v2
    [*] --> Speaking
    Speaking --> Paused: half a second of speech<br/>(after the app's own canceller: of a voice)<br/>(a phone is not paused)
    Speaking --> Speaking: after the app's own canceller,<br/>a sound with no voice and no stop in it
    Speaking --> Cut: words of a sound too short for a pause
    Paused --> Cut: a stop or «подожди», in any voice
    Paused --> Speaking: no words, our own words, a listener's nod
    Paused --> Held: other words
    Held --> Cut: the talk's voice, as soon as it is known
    Held --> Aside: another's voice<br/>(from 2 s of speech, or once it is over)
    Held --> Cut: nobody can tell, once the words are over (3 s at most)
    Aside --> Aside: another's words, in pieces of 2.5 s
    Aside --> Cut: a stop, or the talk's voice
    Cut --> [*]: the phrase is heard to its end and goes to Thinking
```

In `Aside` the answer plays on and is not paused any more.

Where the app itself takes the echo out (section 3), half a second of loud sound is not enough to pause: Silero has to
hear a voice in it. That is what keeps a scrap of our own «хватит» from being heard as a stop, since the stop is looked
for before the echo.

**What is a stop** (`Words::hush`, `VoiceChannel::hush_asked`):

- every word of `stop`, `cancel` and `quiet` of the phrase's language, with fillers around it («ну хватит уже»);
- the assistant's name and a thanks beside it: «ДиВи, хватит, спасибо». Thinking gets «хватит». The names are the
  answering character's, the built-in name in the home's languages, and the words it is called by
  (`gateway/src/computer/voice.rs`, `names`). «Слух» writes a name as it likes, so it is compared by its letters, and
  one letter may be wrong in a name of four or more;
- «подожди» and its kin (`thought.wait`) stop the voice only. Nothing goes to Thinking, and the ear waits 20 s for more;
- **not** a stop: «всё», «спасибо», the name alone. They go on as any words do.

**Why the stop comes before the echo.** Our own words heard back are let go by comparing the text with what we say. So a
stop word that stood in the answer too was lost: Spanish and Portuguese «para» is «for», «молока хватит на два дня» has
«хватит» in it. The price: a computer whose echo is not taken out may stop itself on such a word alone.

**After the app's own canceller** scraps of our speech are left, some 18 a minute, and the recognizer hears words in most of
them. A scrap is told by Silero: no half a second of the piece has a voice in half of it.

- Other words in a scrap stop nothing. Without that an ordinary answer would be cut 49 times an hour of speech, with it
  about once.
- A stop in a scrap does stop. It is almost never false: none in 48 minutes of ordinary answers, two in 40 minutes of an
  answer made of stop words. And a voice cannot be asked for: a person's short «стоп» has one left in it in 26 cases
  of 100 only, in 47 of 100 when it is no quieter than the echo.
- After a scrap the ear listens anew at once (`after_scrap`), so what the person says while the scrap is recognized is
  whole.

Measured on made sound with `echo-trial stops`: echo-canceller.md.

**After the cut.** The ear goes on with the same phrase, opened as a window's with `context.over` set, so Thinking knows
that a stop was said to the voice and not to a work. While Thinking still works and nothing sounds, there is nothing to
pause: words stop the turn and go with its phrase as one, and a stop sends nothing.

With no sample yet, or with «Различать голоса» off, any words cut the answer.

## 6. Who decides what a phrase asks for

```mermaid
flowchart TD
    q["A question about a phrase"] --> w{"The words of the pack are sure?"}
    w -- yes --> done["The answer"]
    w -- no --> d{"A decision model is chosen, and passed this kind's check in this language?"}
    d -- yes --> r["One request for the whole phrase, planned at the door"]
    r -- "sure at the kind's bar, in time" --> done
    r -- "unsure, late, failed" --> seat
    d -- no --> seat["The seat: the fast model"]
    seat --> done
```

| Kind | Asks | Words | Decision model | Fast model |
|---|---|---|---|---|
| `finished` | is the thought over? | yes, with Smart Turn | no | no |
| `window` | is the window closed by it? | yes | no | no (the reader reads the rest) |
| `screen` | a command for the screen? | the call words | after its check | after its check |
| `agent` | answer, think, or give it to the agent? to which task? | an agent's name | after its check | yes |
| `act` | what does it do to the works here? | yes | after its check | never: the face with its tools |
| `allow` | is this a yes to the dangerous question? | yes | after its check, never in a reading | after its check |
| `answered` | did the person already answer what the home asks about an agent's call? | no | no | after its check, else the person is asked |
| `line`, `speak` | what the home says by itself | no | no | yes, `line` after its check |

- **A decision model** (Jev of TypeSafe, one at OpenRouter, or one on a server of the home's own) gives a probability
  for each of the answers and writes no text. It is connected as any model is and chosen on «Мозг» in the row «Модель
  решений». A home without one works as before: the fast model answers, about a second and a half slower.
- **One reading.** All questions of a phrase go to it in one request. Whoever asks first sends it, the others wait for
  the same answer. The rules of a reading are in [voice-path.md](voice-path.md), «One reading at the door».
- **What it cannot give is text.** A task's name and the first words about it are the fast model's.
- **It rests** after three failures in a row, and every question goes past it until it wakes.

The order inside a turn (`thinking/mod.rs`, `turn`), the first that takes the phrase ends it:

1. a stop while a timer rings here;
2. the answer to an app's question;
3. «давай поговорим»: the talk's session begins;
4. a «да» to the face's offer;
5. the answer to a dangerous question (`allow`);
6. an act on a work (`aim`, the kind `act`);
7. the quick steps, the window among them (`fast.rs`);
8. the reader, when the phrase may be about the works;
9. the face, whose first word and every tool wait at the gate for «Сам или агенту».

What is said when words were taken in by a work, or wait for their turn, is chosen in one place for every queue
(`talk/taken.rs`).

### A question with options, and a microphone turned off

- **A choice is said with its options** (`talk/said_options.rs`): the fast model puts the question and the options into one
  phrase, and without it in three seconds the home lists them. A question that names them already is said as it is.
- **A microphone turned off by hand opens only by hand.** Every way of listening goes through one gate (`Channel::listen`): the
  window under a question, a session's listening on, a word. The question stays on the screen. With the microphone on again
  the talk listens, and what is said answers the question that still stands. A press of the talk key hears one thought.
- **What the home asks about an agent's call** is asked in that task: home-questions.

### What ends a call in words

To a person «Разговор» is a call, so the words for a call end it (`Words::ends_call`). The whole phrase has to be such
words, with fillers, a thanks and the assistant's name around them.

- **It asks to**: «сбрось звонок», «положи трубку», «отключайся» (`call.end`). Thinking ends the talk before any model
  (`thinking/fast.rs`, `talk_asked`), whatever works go on: they go on without the call. The computer says «Хорошо,
  больше не слушаю», a phone closes the talk at once. «Отмени звонок» is not among them, it is of the calendar.
- **A goodbye**: «спасибо, пока», «до связи» (`call.bye`). It is answered as any phrase, then the call ends. As the answer
  to a question («Что ей написать?») it is only an answer, and «а пока…» is a thought that goes on.
- «Спасибо», «хватит», «всё» (`window.close`) end the call too, once answered, but not while a work of it acts.
- Any other words are the face's: its tool `talk_mode`.

### A live model in a call

Off by default («Разговор» → «Дополнительно» → «Живой разговор»). In a call the person began on this computer a live
model of a cloud hears and speaks by itself, and hands every request to DuoWave
(plans/audio-providers.md, stage 4).

```mermaid
flowchart LR
    mic["Microphone"] --> line["The line: services/live.rs<br/>GPT-Live, Gemini"]
    line -- "the model's voice" --> out["Speaker"]
    line -- "a request, in the person's words" --> chan["channel/live.rs"]
    chan -- "a phrase" --> think["Thinking"]
    think -- "the answer, piece by piece" --> chan --> line
    line -- "what it answered by itself" --> chan -- "Told::Aside" --> mem["The chat and the talk's memory"]
```

- For Thinking it is a talk as any other: the same door, the same phrases, the same events back.
- No pieces are cut and no waits are counted: the model hears when a phrase is over. «Стоп», «подожди» and a phrase over
  the answer are still found in the person's words here, and the sound ends at once. So are the words that end the call:
  a model that answers them by itself, with no request, leaves it 2.5 s after them, once it is silent.
- The channel's own ear opens for what the model must not hear for us: the answer to a dangerous question, a session of
  a part, an app's word. The model hears silence meanwhile.
- Private words, a dangerous question, notices and a timer's line are said by our own voice, and so is an answer the model
  did not begin in eight seconds.
- A line that breaks leaves the call to our own ear and voice, with the last eight seconds of the sound. The island and
  the chat's call say so, and why.

## 7. What the log says

`course_events`, written through `CourseLog`. Numbers and choices; the words only where the table says so in
[course.md](course.md).

| Event | Tells |
|---|---|
| `talk.endpoint` | where a thought ended: Smart Turn's chance and the words' verdict for each piece |
| `talk.voice` | whose voice: own, same, other, unsure; the likeness, the seconds, the sample |
| `talk.over` | words over our speech: cut or on, and `why`: stop, wait, same, other, unsure, short, ended, unknown, echo, nod; who cancelled the echo (`canceller`) and, when the app did, by how many dB (`taken`) |
| `talk.joined` | a phrase said while Thinking worked: joined, alone, stopped, another |
| `talk.line` | a line of ours, to its end or cut, and what cut it |
| `talk.session` | a session began or ended, and why |
| `talk.live` | a live model's line in a call: opened, failed, broke or left, how many requests it handed over and how many phrases it answered by itself |
| `window.taken`, `window.dropped` | what the open window did with a phrase, and the voice |
| `work.answer_refused` | a «да» that did not count, `why` = `other_voice` among the rest |
| `offer.open`, `offer.answered` | the face's offer |

What «Чутьё» answered, by which step and model and how sure, is in the table `sense_journal`, beside what was really
done. To look at a home's last talks over the answer:

```sql
SELECT at, json_extract(data, '$.as'), json_extract(data, '$.why'), json_extract(data, '$.like')
FROM course_events WHERE kind = 'talk.over' ORDER BY at DESC LIMIT 20;
```

## 8. The switches

| In the panel | The setting | Default |
|---|---|---|
| «Голос и слух» → «Слух» → «Различать голоса» | `talk_voice` → `voices` | on |
| «Голос и слух» → «Перебивать голосом» | `talk_voice` → `barge_in` | on, where the echo is taken out |
| «Голос и слух» → «Слух» → «Не слышать свой голос» | `talk_voice` → `canceller` | a Mac: on. Windows and Linux: off, experimental |
| The talk key | `talk_key` | a Mac: the right ⌥, with ⌥Space beside it until one is chosen. Elsewhere Alt+Space |
| «Слышит ли компьютер себя» → «Проверить» | `talk_voice` → `echo` | not made; a failed one keeps speaking over off |
| «Разговор после ответа» | `talk_voice` → `after_answer` | off |
| «Живой разговор» | `cloud_speech` → `live` | off |
| «Мозг» → «Модель решений» | `sense.models` → `small` | none |
| «Кто может разрешать» | `yes.from` | voice at the computer: all but the most dangerous |

The numbers in the ear are constants at the head of `channel/mod.rs` (`BARGE_*`, `HELD_*`, `ASIDE_PIECE`), in
`endpoint.rs` and `thought.rs`; the lines of the voices are `LINES` in `voices/mod.rs`.

## 9. Where it is in the code

| Part | Where |
|---|---|
| The channel, one task that owns the state | `crates/duowave-ears/src/channel/mod.rs` |
| The talk key: which one, a tap, a hold, a dropped press | `settings/definitions.rs` `talk_key`, `crates/duowave-dictation/src/talk.rs`, `desktop/src-tauri/src/hotkey.rs` |
| The device's sound, as the ear sees it | `crates/duowave-voice/src/ear/port.rs`; a Mac `desktop/src-tauri/src/audio_port.rs`, Windows and Linux `pc_port.rs` |
| Pieces and pauses | `channel/endpoint.rs`, the hearing core's `endpoint` |
| Smart Turn beside the words | `channel/shadow.rs`, `crates/duowave-hearing/src/turn/` |
| A live model in a call | `channel/live.rs`; its line `crates/duowave-speech/src/services/live.rs`, a file for each service beside it; which model, `HomeLive` in `gateway/src/computer/voice.rs` |
| A phrase's voice in the channel | `channel/voices.rs` |
| The app's own echo canceller | `crates/duowave-hearing/src/echo.rs`, `echo/` (`own.rs`: the line to a port, `software.rs`: AEC3, `seen.rs`: headphones) |
| Who takes the echo out, and the reference | `Echo`, `Canceller` in `crates/duowave-voice/src/ear/port.rs`; `desktop/src-tauri/src/audio_port.rs` (a Mac), `pc_port.rs` (Windows, Linux) |
| A voice or a scrap over the answer | `Voiced` in `channel/mod.rs` |
| The voices' model, the sample, the lines | `crates/duowave-hearing/src/voices/`, weights in `crates/duowave-hearing/models/` |
| A phone as an ear | `channel/phone.rs`, `gateway/src/computer/phone_talk.rs` |
| How the computer's ear is put together | `gateway/src/computer/voice.rs` |
| The words of a language | `crates/duowave-sense/src/sense/words.rs`, `gateway/locales/sense/` |
| The cascade | `crates/duowave-sense/src/sense/`, `crates/duowave-brain/src/dialog/sense_models.rs` |
| Decision models: the request, the check | `dialog/sense_decisions.rs`, `dialog/llm/decisions.rs` |
| One reading | `talk/reading.rs`, `OurThinking::plan` |
| The turn | `crates/duowave-brain/src/thinking/mod.rs`, `fast.rs`, `aim.rs`, `allow.rs` |
| The rule of a dangerous yes | `crates/duowave-base/src/core/danger.rs`, `crates/duowave-brain/src/talk/allow.rs` |

## 10. How to check it

```bash
# The ear: pieces, sessions, speaking over, voices. A test's clock, no sound needed.
cargo test -p duowave-ears --lib
# Every stop and wait word of all 14 packs over our voice.
cargo test -p duowave-sense --lib words
# The voices' model on made sounds, the lines, the sample; the app's echo canceller on made noise.
cargo test -p duowave-hearing --features voices,echo --lib
# The rule of a yes, the reader, the window.
cargo test -p duowave-base -p duowave-brain --lib
# The whole program: a phrase through the door to an act.
cargo test -p duowave
```

In a test of the ear a voice is told by its loudness (`by_loudness` in `channel/tests.rs`): `voice()` is the person,
`tv()` is another. `answering_with(line, heard)` begins a long answer and gives what is heard over it;
`over_the_app_s_canceller(heard, model)` does so where the app cancels the echo.

By hand, with real sound: the lists in voices-apart (1–16),
sense-decision-models (20–24) and
echo-canceller (1–6).

## 11. What is known not to work, and what is not built

- **From across the room** one phrase in seven of the person's own is taken for another's (a trial at one home). That is
  why another's voice never drops words unread.
- **Under a second of speech** nobody can tell. A short «да» of a guest still counts where a «да» of the person would,
  except for the dangerous ones, which ask for the question on the screen, quiet and, for the most dangerous, the act named.
- **A voice over our own sound** was never measured: the echo cancelling may bend it. `talk.over` is there to show it.
- **The first second** of our speech is deaf, while the echo cancelling settles.
- **The first «стоп» in a language never heard before** may miss while its pack is being fetched.
- **12 of the 14 packs** were translated by a model and checked by tests, not by people who speak them.
- **Windows and Linux**: the app's echo canceller was never heard there by a person, so it is off until switched on. Until
  then nothing takes our sound out, and an answer is stopped by the key.
- **Not built**: a kept «Мой голос» (it could be the proof a payment at a speaker asks for, see `dangerous-yes`); voices at the
  speakers' own microphones; full-duplex speech models in place of the pipeline; the sessions of outside programs.

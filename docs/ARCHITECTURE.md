# DuoWave: architecture

DuoWave is a home voice agent. Its hub is one Rust program, `duowave` (`gateway/`, [README](../gateway/README.md)). It
runs on a computer, in Docker or on a small device, and there without the heavy parts (`--features station`). The
panel is a React web app (`panel/`) built into the program. New features come as packages (`packages/`, code in
QuickJS or WASM) and as app programs (`apps/`): apart from the core, with their own rights and memory budget ([how to
write one](plugins/AUTHORING.md)).

DuoWave hears through ears: the computer's microphone, a speaker, other hardware. Every ear talks to Thinking through one
ear contract (`ear` on the Voice floor), so Thinking does not know which device it hears.

## The path of one phrase

```
ear ──────────────▶ hearing ─────▶ Thinking ───────────────▶ voice ──────────▶ the answer's sound on the same ear
computer mic,       speech/        skills/: the route        speech/tts
speaker, device     VAD, text      dialog/: the model
```

In detail: [the voice path](architecture/voice-path.md). For the computer's and a phone's ear, with diagrams: [talk by
voice](architecture/talk-by-voice.md).

## Hardware as a speaker

Hardware joins as an ear: an adapter to the ear contract and the small build. The first such device
is a rooted Yandex Station. Its voice server's address (`aliced.uniProxyUrl` in `quasar.cfg`) points at the hub.
Activation and the account stay with Yandex, and only the voice connection comes to us. The station's voice protocol
(uniproxy) is our own implementation, not a port of someone else's code: it is described from the station's observed
behaviour and the smallest field schema needed for compatibility (`crates/duowave-yandex-station/proto/station-protocol.proto`).
A feature the home gave to Yandex (the `yandex` route) goes to Yandex as it is.

Other hardware, such as a Raspberry Pi with a microphone and a speaker, is meant to join the same way: the same small
build and its own adapter to the ear contract.

## Floors

The hub's modules stand on floors. A module uses its own floor and the ones below, as in a house: you go down from
the kitchen to the cellar for a jar, not the other way round. The floors are workspace crates ([the
plan](plans/modular-gateway.md)):

- Speech core: `crates/duowave-speech`
- Base: `crates/duowave-base`
- Files: `crates/duowave-files`
- Rights: `crates/duowave-rights`
- Search: `crates/duowave-search`
- Voice: `crates/duowave-voice`
- Ears: `crates/duowave-ears`
- Thinking: `crates/duowave-brain`
- Request journal: `crates/duowave-request-logs`
- Yandex Station: `crates/duowave-yandex-station`
- Apps: `crates/duowave-apps`
- Home: `crates/duowave-home`
- Computer only: `crates/duowave-pc`
- Program: `gateway/src/` (the crate `duowave`)

Every crate and the program pass on the modules of the floors below under the same names, so `crate::config` in any
crate and `duowave::config` from outside read as before. The compiler itself holds the walls between the crates. Tests
that need the whole hub (`App`) live in the program (`gateway/src/whole_tests`). The crates' shared test helpers are
behind the `testing` feature.

| Floor (bottom up) | What is there | Modules |
|---|---|---|
| The computer's screen | what is on the screen of a Windows or Linux computer, for «Управление экраном»: the button under a press, the program in front, a program by its name, the few keys of instant commands, the line around the screens. Only the desktop app takes it, a Mac's app does all this itself (`crates/duowave-screen`, none of our floors under it, plan) | the crate's own files |
| Hearing core | recognition on the computer itself (the worker, the models' catalog and their download), VAD, the end of speech, whose voice a phrase was said in, the sound's levels; the capture, dictation and call-notes cores beside it (`crates/duowave-hearing`, `duowave-capture`, `duowave-dictation`, `duowave-meetings`, none of our floors under them) | `audio` `endpoint` `heard` `language` `level` `local` `recognizer` `says` `vad` `voices` |
| Speech core | a text said and speech heard by a service or a server outside the program: the clouds with a card each and any server of OpenAI's form, the live talk with a model, ready phrases, the audio and its codecs (`crates/duowave-speech`, none of our floors under it but the hearing core, plan) | `asr` `audio` `languages` `program` `services` `test_audio` `tts` |
| Door | the door between the audio interface and Thinking: its messages, the `Thinking` trait, a hand's spec (`crates/duowave-door`, none of our floors under it) | `door` |
| Base | settings and `.env`, the SQLite database and migrations, secrets, outgoing HTTP, API answers and who asks, languages, shared types and events, home networks and how long data is kept | `config` `storage` `secrets` `utils` `platform` `locale` `core` `settings` `operations` |
| Files | what files were and what is marked in them: a number for each file, its versions with their bytes, one step for each run or press, working copies, into the person's folder and back; the shape of a mark. It knows no chats and no tasks: whoever uses it gives a label, a key and words (`crates/duowave-files`, plan) | `files` |
| Sense | one judge of phrases for both sides of the door: is the thought over, is it ours, what a phrase in the window is (`crates/duowave-sense`) | `sense` |
| Rights | the core of Links: addresses, steps, the rule, the call chain, consent, the journal, the provider contract, saved links; people, roles and API keys | `rights` `access` |
| Search | one search of the home for the model and, later, for agents: the source's contract, the registry, the FTS5 index in the same database, words of any language split and stemmed (charabia, rust-stemmers); each floor above brings its own sources: Thinking the works and the chat, Request journal the requests ([contract](architecture/search.md), plan) | `search` |
| Voice | VAD, recognition, synthesis, the end of a phrase; stubs of own voices and the model store¹; the ear contract: what an ear says about itself, what it can do (volume, player, timers…), the home's modes and the choice of station or microphone | `speech` `voice_lab` `models` `ear` |
| Ears | the voice channel: the computer's own, and a phone's talk on every hub. It talks to Thinking through the door and builds without it (plan) | `channel` |
| Thinking | Thinking behind the door, models and the roads to them (Settings → Thinking), sign-in to providers, talk without a speaker, memory, characters, skills and routes, long tasks, night work; the inbox, the clock, the outbox and the Dispatcher | `dialog` `router` `oauth` `talk` `thinking` `memory` `characters` `skills` `tasks` `sleep` `inbox` `clock` `outbox` `dispatch` |
| Request journal | the journal of requests, and the panel's live channel, which shows each request as it goes | `requests` `live` |
| Yandex Station | the Station's adapter to the ear contract: its protocol, sessions and commands, the link to Yandex (behind the `yandex-station` feature), media, journal and debugging; stations and their approval; the wake word | `gateway` `stations` `activator` |
| Apps | the package engine (QuickJS, WASM), app programs, the upper part of Links: cards, panel routes, providers, capabilities, connections, MCP, the screen, MIDI, the client protocol (the Now feed for the panel and the phone) | `plugins` `apps` `bus` `capabilities` `client` `connectors` `mcp` `screen` `midi` |
| Home | where the hub runs, helpers, the home and devices, the home server, the way out to the internet, updates, `/health` | `placement` `helpers` `home` `home_server` `egress` `updates` `health_status` |
| Computer only² | calls (WebRTC, LiveKit, SIP, Telegram), agents' works, the own agent and its machine, dictation in any program, call notes, «Управление экраном» (clicks and types on the computer's screen with Dexter-1: a Mac with Apple silicon, Windows and Linux with an NVIDIA card); the computer parts of lower floors' modules under the same names: the voice lab and the model store, own recognition and own voice, character voices, being a Turbo (the built-in Turbo, taking a link, helping a home, finding the home), Turbo devices, installing a station over SSH and finding it, moves, watching the stations' gateways, running MCP programs, ElevenLabs, system permissions (local network, microphone, firewall) | `calls` `works` `permissions` `own_agent` `dictation` `meetings` `touch` + parts of `voice_lab` `models` `speech` `characters` `helpers` `home` `home_server` `placement` `stations` `mcp` `capabilities` `platform` `settings` |
| Program | building everything (`app.rs`), links between modules (`links/`), plugging in the computer floor (`computer/`), the built-in panel, developer commands | `app` `links` `computer` `panel` `tools` |

¹ In the small build (`--features station`) the voice lab and the model store answer 501. ² Not in the small build.

The core of Links, the rights for everything in the system, stands on its own floor, Rights, right above Base
(`rights`). Up in `bus` stay the cards, the panel routes and the providers. Thinking talks not to a device but to the
ear contract on Voice (`ear`). The Yandex Station, the computer's microphone or other hardware are adapters to it. The
Station's adapter (`gateway/commands` and the protocol) is behind the `yandex-station` feature, and DuoWave builds
without it.

Everything only the computer has, the Turbo side included, is on the Computer only floor (`crates/duowave-pc`). Its
piece of a lower floor's module lives there under the same name (`pub mod models { pub use duowave_voice::models::*; … }`),
and the lower module keeps a socket: a small trait (`CharacterVoicing`, `ComputerHome`, `PlacementComputer`,
`mcp_connection::Programs`). In the small build the socket is empty and answers as the old stubs did. The program plugs the
floor in at one place, `gateway/src/computer/` (build steps, start and stop, routes, parts for handlers), under one
mark: in the small build `computer/none.rs` stands there, with the same names and nothing behind them. Shared code
asks `core::build::computer()` whether the program has the computer floor (`duowave_pc::install()` tells it at start).

The door and Sense (27.11.2026, the contract): the door is a crate below every
floor, so either side can move to a repository of its own and take the door by its version. Sense stands right above
Base and gets its model steps from above. The audio side (an ear's session, the computer's channel) holds
`Arc<dyn Thinking>`.

The wall of the voice engine (30.12.2026, the plan): the voice channel stands below Thinking,
talks to it only through the door, and is given the rest at its start (`channel::Deps`: the computer's player, the
home's clock, the journal of its requests). So `duowave-ears` builds without `duowave-brain`, and
`scripts/check-core-deps.sh` holds it. The Station's session still calls Thinking past the door in places, so its
adapter stands above Thinking, in a crate of its own.

The hearing core (04.12.2026, the plan) stands below every floor, and no floor of
ours is among its dependencies (`scripts/check-core-deps.sh` checks this with `cargo tree`). So the dictation and
call-notes programs can take it from the public repository by tag. It holds no language of its own: what it tells a
person comes out as a `Say`, and DuoWave words it as before (`duowave-pc`, `speech/asr/local/words.rs`). Voice and
the computer's floor pass its modules on under their old names (`speech::vad`, `speech::asr::local`).

The speech core (30.12.2026, the plan, step 3) is made the same way: it reads no settings, no
database and no secrets. What it needs of the program is handed in as a `Program`: the HTTP client, the household's
language, how a text's language is told, what is at home. The account's board counts a subscription's calls as its
`Counter`. Voice passes the core on under the old names (`speech::tts`, `speech::asr`, `speech::services`,
`speech::audio`) with DuoWave's `Program` already in (`speech/program.rs`), and keeps the state: which voice, which
keys, which models (`cloud_speech.rs`, `voice_service.rs`, `speech_service.rs`).

Always-on (05.12.2026, the plan): what comes to the home from outside (a Telegram message, a
timer's run, a work's result) is an event in one inbox (`inbox`, table `agent_inbox`), and one worker runs a
conversation's events as one turn, so a stop loses nothing and nothing is said twice. The clock (`clock`,
`agent_timers`) keeps every timer: an agent's watch and regular task, an app's rhythm, a delayed command. What the home
says first goes through the outbox (`outbox`, `agent_outbox`): rules A (quiet hours, the agent's freedom, limits per
source), then Sense's judge `speak`. The Dispatcher (`dispatch`) picks who takes a task: the hands, Thinking or an
agent. Sense keeps its journal in `sense_journal`. The own agent lives in its own Linux machine with
no network card and one line to DuoWave (Virtualization.framework on a Mac, KVM through libkrun on Linux, a WSL
container session on Windows; the seam: `own_agent/machine.rs`): Hermes by default or the light box (FreeHand).
The diagrams of both: [architecture/always-on.md](architecture/always-on.md).

The floors are written in [`gateway/layers.json`](../gateway/layers.json), and CI checks them with
`scripts/check-layers.mjs` (under a second, no build). Since 24.11 it has no exceptions: every floor goes only down,
and a new link up fails the check. What a module needs from a floor above comes to it as a word on a floor below, a
small trait (the upper floor implements it) or a hook (`utils::http`). No module takes the whole hub (`App`): routes
take only what they need (`Uses`, `Provides` from Base's `platform/http/state.rs`, the example is `locale/mod.rs`), and
what a module needs from the hub after the build comes from `links/` (for example, `src/links/helpers.rs`).

## Four rules

1. **New things go in their own place, the core does not change.** A new feature is first tried as a package or an app.
2. **Up goes through a trait.** If a module needs a floor above, it declares a small trait of what it needs, `links/`
   implements it on top of the real service, and `app.rs` passes it in at build.
3. **A small device gets only what it needs.** What a speaker does not need is on the Computer only floor
   (`crates/duowave-pc`, feature `pc`). A Yandex Station Lite 2, for example, has ~120 MB of free RAM and ~34 MB free in `/data`, the program is
   already ~20 MB, and an update needs room for one more.
4. **What is worth looking back at goes to one event log.** A new part whose actions someone may want to see,
   analyse, hand over or learn from (a work system, an agent, a background job, an app's long action, a new kind of
   question or decision) writes short events into `course_events` through the one writer `CourseLog`, with the course
   it belongs to and how each event is known. Its own table holds only its working state (queues, states, budgets);
   it starts no journal of its own for history. Screens, the night, rules and exports read the event log, not the
   parts' tables. New kinds go to `course/kinds.rs`, and the part adds its line to the register in
   [architecture/course.md](architecture/course.md#who-writes-what). What is not an event:
   plans/course-and-lessons.md.

Paths `src/…` in the docs are from `gateway/`. A code comment that points at a `.ts` file is about the old Node
gateway, which is in git under the tag `node-gateway-last` ([gateway/PORTING.md](../gateway/PORTING.md)).

## In detail

| Section | File |
|---|---|
| The voice path: how an ear reaches the hub, layers, speech, the answer | [architecture/voice-path.md](architecture/voice-path.md) |
| Sessions a person begins in Claude Code or Codex by hand: the common layer, the cards, the plugin, a program's own sign-in | [architecture/program-sessions.md](architecture/program-sessions.md) |
| Talk by voice, with diagrams: the computer's and a phone's ear, whose voice, speaking over the answer, who decides | [architecture/talk-by-voice.md](architecture/talk-by-voice.md) |
| How to make an ear: the request, its events and limits, a sample client | [ear.md](ear.md) |
| The platform: people, rights, settings, connections; how to add a setting, a right, a route, an event, a migration | [architecture/platform.md](architecture/platform.md) |
| Where the hub runs: a computer, a speaker, helpers | [architecture/placement.md](architecture/placement.md) |
| The home and devices | [architecture/home.md](architecture/home.md) |
| Packages and plugins, what we call things and where they run | [architecture/packages.md](architecture/packages.md) |
| The Links bus | [architecture/bus.md](architecture/bus.md) |
| The rules of a card: the parts, the places, what only the hub sets, the details behind «⋯» | [architecture/cards.md](architecture/cards.md) |
| The event log and the course: one table for what happened, the writer, the register «Who writes what» | [architecture/course.md](architecture/course.md) |
| Search in the home: one tool, sources on their floors | [architecture/search.md](architecture/search.md) |
| Talk without a speaker, the talk layer | [architecture/talk.md](architecture/talk.md) |
| The passport: what an agent is told of the home with every task, `home_brief`, examples; a session's passport, decided | [architecture/passport.md](architecture/passport.md) |
| Always-on and the agent's machines: diagrams of the live and background lanes, the outbox, the machine, the boxes | [architecture/always-on.md](architecture/always-on.md) |
| Thinking behind the door: `OurThinking`, the card, the rounds, the turn's line | [architecture/talk.md](architecture/talk.md#thinking-behind-the-door-cratesduowave-brainsrcthinking-plan) |
| Debugging comes first | [architecture/debugging.md](architecture/debugging.md) |
| The Yandex Station protocol pitfalls | [architecture/protocol-pitfalls.md](architecture/protocol-pitfalls.md) |
| Stages, the move from Node | [architecture/history.md](architecture/history.md) |

How to write an app: [plugins/AUTHORING.md](plugins/AUTHORING.md). How to build and run:
[gateway/README.md](../gateway/README.md).

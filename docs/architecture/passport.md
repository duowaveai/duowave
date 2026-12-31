# The passport: what an agent knows of the home before it begins

Part of the description of how DuoWave is built: [ARCHITECTURE.md](../ARCHITECTURE.md). The state of 26.12.2026.

An agent is a program of its own with a memory of its own. It does not know which apps the home has, what goes on there
now or how the person likes things done. The **passport** is one short text that tells it. The word is used for two things,
and only the first is built:

| | What it tells | State |
|---|---|---|
| **The home's passport** | what the home has and what goes on in it now | built, every task of an agent begins with it |
| **A session's passport** | what one session of an outside program (Claude Code in a terminal) was asked, does and left | decided on 24.12.2026, not built: [below](#a-sessions-passport-decided-not-built) |

(`Offer` in `router/policy.rs` calls a model's name, place and price a passport too. It is only a word in a comment.)

## The home's passport

### Where it is made and who gets it

```mermaid
flowchart LR
    subgraph floors["Each floor gives its own list"]
        now["now: what goes on"]
        wishes["wishes: what the person asked to keep to"]
        agents["agents: who takes tasks"]
        apps["apps"]
        connections["connections an agent may use"]
        devices["devices and screens"]
    end
    floors --> passport["Passport<br/>talk/passport.rs<br/>at most 1500 tokens"]
    passport -->|"under the note, with every task"| agent["An agent that takes tasks:<br/>the built-in one, the simple one, a connected one"]
    passport -->|"home_brief, when it asks"| outside["Any program on /mcp/home<br/>with the right agent.home"]
```

It is never stored. The text is made anew each time from the lists as they are at that moment.

**What an agent gets with a task, in this order** (`AgentLink::messages`, `crates/duowave-apps/src/mcp/agent_link.rs`):

1. the note: how to behave in this home, in what language to answer, where to put files, what to ask about first;
2. **the home's passport**;
3. what was said in the chat just before the task, so that «it» and «there» can be understood;
4. the task itself.

A program that a person connected over MCP by themselves gets no note and no passport by itself: DuoWave does not write
its prompt. It asks for the passport with the tool `home_brief`. The skill `duowave-home` tells it to begin with that.

### The parts

They stand in this order, and each floor adds its own at start (`Passport::add`).

| Part | What it says | Where it comes from |
|---|---|---|
| `now` | works going on and what was asked of them, what waits for an answer, what ended within a day, projects, apps switched on. The same block the talk's model reads and the person sees in «Что сейчас знает Мозг» | `talk/now.rs` |
| `wishes` | the wishes kept in memory: «answer briefly», «make widgets with Claude Code» | `MemoryService::wishes` |
| `agents` | the programs that take tasks, the names people call them by, how they are connected. One switched off in «Программы с ИИ» is not named | `Systems` in `talk/systems.rs` |
| `apps` | a title and one line, 90 characters at most | `gateway/src/app.rs`, from the packages |
| `connections` | the MCP servers whose tools an agent may call, and how many tools | `gateway/src/app.rs` |
| `devices` | the speakers and the computer, each with whether it plays and how loud; how many phones are paired and on the line; screens, keyboards and the like, on which computer, ready or asleep. Asked for alone, it also names what plays and each phone | `DevicesPart` in `gateway/src/links/thinking.rs` |

A part with nothing to say is left out with its heading.

### Size

- The whole passport is at most 1500 tokens, one part in it at most 400. A token is counted as three letters
  (`now::tokens`), so the real number is a little lower in English.
- A part that is too long is cut at the end of a line and ends with «…».
- A part for which no room is left is dropped whole, and the last line names it: `Left out for room: devices.`
- `home_brief {"part": "apps"}` gives that part alone, up to 6000 tokens.

### Who reads it, and what it must not tell

- **With a task it is read as the household**, not as the person who asked: only the home's wishes are in it. A wish that
  a person keeps private is not.
- **`home_brief` is read with the caller's own view.** The key of a person sees the home's wishes and that person's own.
- The right for the tool is `agent.home`. The built-in agent and the simple one have it from the start, a connected one
  gets it when it is let take tasks («Кто берёт задачи»).
- It goes to whatever model the agent works with, a cloud one too. So a new part names things and does not quote them: no
  letters, no messages, no keys, no addresses.

### Example: with a task

«What markets are open in the centre tonight?» goes to the agent. The home is made up.

```
The home now (DuoWave's passport; home_brief gives any part in full):
Now:
Now (keep it in mind, do not retell it unless asked):
- Working on [w22]: Agent "Markets tonight" — 1 s, thinking. Asked: "what markets are open in the centre…".
- Working on [w21]: Agent "A week in the mountains" — 2 min, writing code. Asked: "make a plan for a week…"; "+ with a child".
- Lately [w20]: Agent "Flights in March" — done.
Projects: site, garden.
- Apps switched on: Weather [weather], Radio [radio], Calendar [calendar]… (13).
The person's wishes, keep to them:
- Prices in euros.
- Widgets are made with Claude Code.
Agents and work systems:
- DuoWave (DuoWave): runner
- Claude Code (Claude Code, claude): hooks
- Agent (agent): agent-link
Apps:
- Weather: The weather by voice: now, tomorrow and for the week.
- Calendar: Your calendar by voice and as a widget: today, tomorrow and the week.
…
Connections an agent may use:
- Google Maps: 7 tools
Devices and screens:
- Computer screen: MacBook ("ready")
- MIDI keyboard: MacBook ("asleep")
```

What the agent does better with it:

| The person says | Without the passport | With it |
|---|---|---|
| «What markets are open tonight?» | prices in the local currency | prices in euros, as wished |
| «Make me a weather widget» | writes one from nothing | sees the app «Weather» and asks whether to change it |
| «And add this to the plan for the mountains» | does not know which plan | sees work w21 and adds to it (`work_tell`) |
| «Show it on the big screen» | asks which screens there are | sees the devices and calls the right one |
| «Find it on the map» | searches the web | sees the connection «Google Maps» and uses its tools |

### Example: a program asks by itself

Claude Code in a terminal, connected to the home over MCP:

```
home_brief {}
→ The home now (DuoWave's passport; home_brief gives any part in full): …

home_brief {"part": "devices"}
→ Devices and screens:
  - Computer screen: MacBook ("ready")

home_brief {"part": "lights"}
→ No part «lights». The parts: now, wishes, agents, apps, connections, devices.

home_brief {"part": "connections"}      (nothing is connected)
→ Connections an agent may use: nothing now.
```

### What it is not

- **Not the talk's picture.** What the fast model and a decision model read of the moment is `recent_in` of the talk and
  the works the phrase may be about ([talk-by-voice.md](talk-by-voice.md)). The block `now` is common to both.
- **Not the wake card.** A background wake reads `HomeWakeCard` (`gateway/src/links/always_on.rs`): the wishes, the
  timer's last run, «Сейчас» and what memory knows of this very matter, at most 2000 tokens.
- **Not history.** What happened is in the event log ([course.md](course.md)).

### How to add a part

1. Give it from the floor that owns the list, next to the others in `gateway/src/app.rs`:

   ```rust
   passport.add(Arc::new(FnPart {
       id: "rooms",
       title: "Rooms",
       short: Box::new(move |_principal| rooms.upgrade()?.lines()), // None: nothing to say
       full: None,                                                  // None: the same list, with more room
   }));
   ```

2. Hold the owner by a `Weak`: the passport lives as long as the hub.
3. Read by the `principal` if people may see different things.
4. Put it where its weight is: what stands last is the first to be left out.
5. Name it in the skill `skills/duowave-home/SKILL.md`. The tool `home_brief` lists the parts by itself.

Tests: `cargo test -p duowave-brain --lib passport`.

## A session's passport (decided, not built)

The owner's decision of 24.12.2026: the hub keeps a **passport** of an outside program's session, and its talk is read from
the program's own file only when somebody asks. No copy of the talk is kept. The reasons: DuoWave is a router, a copy
would take room, hold private words and tie us to a format that is not ours.

**What there is today.** A session of Claude Code started by hand reports to the hub through our plugin's hooks and becomes
a work with a title, a state and its last message. Its steps, what it asked and what it made are mostly empty. What is
missing and in what order to build it: `docs/plans/agent-sessions.md`, which waits for the owner's word.

**What the passport should hold.** One record a session, not one a request:

| Field | Example |
|---|---|
| the program, the folder, the project | Claude Code, `~/projects/site`, site |
| what was asked, all of it in short | mend the sign-in; then: add a test for it |
| the state | works, waits for an answer, idle, ended, failed |
| what it does now, one line | runs the tests |
| the open question with its options | «Which base: SQLite or Postgres?» |
| what it made | 3 files, 1 commit, tests passed |
| the outcome in two lengths | up to 12 words to say aloud, 3–5 sentences on request |
| where its own file is | a path, read only on request |

**How it would sound.**

| The person says | The answer comes from |
|---|---|
| «How is it going there?» | the passport: «Claude Code is mending the sign-in in site, it runs the tests now» |
| «What is it asking?» | the passport: the question and its options |
| «Take Postgres» | goes to the session as its answer |
| «What did it change?» | the passport: the files and the commit |
| «Why did it drop the old way of signing in?» | the program's own file, read now, for this question only |
| the same, when the file is gone | «I have only the outcome of that session», and the outcome |

**Two rules for whoever builds it.** The passport is a line and a pointer, as everything a talk keeps
(task-threads.md, section 4): the whole is opened when asked for. And its history goes to the
event log through `CourseLog`, not to a journal of its own ([course.md](course.md)).

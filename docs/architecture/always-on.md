# Always-on and the agent's machines: the diagrams

How the home works since 0.25.0: agents that wake by themselves, one inbox, one clock, one outbox, the Dispatcher
that picks who takes a task, and the agent's own Linux machine on a Mac. The design and its decisions are in
the plan; the machine is in home-agent.md and
light-box.md; the box files are in [agent-box/](../../agent-box/README.md).

The diagrams are Mermaid: GitHub, Forgejo and most editors draw them.

## 1. The whole picture

Where each part runs. The centre is the hub: the Mac app, or a station when the home has one as its centre. The
agent's machine runs only on a Mac.

```mermaid
flowchart TB
    subgraph people["The person"]
        direction LR
        voice["Voice: station, Mac mic"]
        chat["Chat: panel, app, phone"]
        tg["Telegram"]
    end

    subgraph hub["The hub (centre): the duowave program"]
        direction TB
        subgraph live["Live lane"]
            door["The door"] --> thinking["Thinking"]
            thinking <--> dispatch["Dispatcher"]
        end
        subgraph background["Background lane"]
            inbox[("agent_inbox")] --> worker["The worker"]
            clock[("agent_timers")] --> inbox
        end
        works["Works"]
        outbox[("agent_outbox")]
        homeline["/mcp/home"]
        modelr["Model: models, budgets, Spending"]
    end

    subgraph mac["The Mac only"]
        direction LR
        vm["The agent's machine: Hermes or the light box"]
        systems["Work systems: Claude Code, bb"]
    end

    cloud["Model providers"]

    voice --> door
    chat --> door
    tg --> inbox
    worker --> dispatch
    dispatch --> works
    works --> vm
    works --> systems
    vm --> homeline
    homeline --> clock
    homeline --> outbox
    works --> outbox
    outbox --> people
    thinking --> modelr
    vm --> modelr
    modelr --> cloud
```

- **Live lane:** a phrase the person waits for goes through the door to Thinking, with no queue.
- **Background lane:** everything nobody waits for now goes through the inbox: a Telegram message, a timer that came,
  a work's result.
- **Everything the home says first** goes through the outbox. Live answers do not.
- **Every model call** of Thinking, Sense and the agent goes through Model (Settings → Model): one router, one budget, one Spending sheet.

## 2. The live lane: one phrase, one answer

Thinking starts at once, and the Dispatcher decides on the same phrase beside it (R3). Before Thinking says its
first words it waits for that decision (`Dispatch::gate`, at most 8 s + 1 s), so a phrase gets one answer.

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant D as Door
    participant T as Thinking
    participant R as Dispatcher
    participant S as Sense (route)
    participant W as Works
    participant O as Outbox

    P->>D: “compare three laptops and pick the best”
    D->>T: the phrase
    D->>R: the same phrase, beside (marked «deciding»)
    par Thinking's model starts
        T->>T: first round of the model
    and the Dispatcher climbs its ladder
        R->>R: 1 the address (“agent, …”)
        R->>R: 2 “Always” words, quick hands
        R->>S: 3 the model: which card?
        S-->>R: agent, how «work», sure 0.9
        R->>R: 4 the policy: careful mode asks
    end
    alt Asked
        R->>O: “The agent can work on this in the background… Hand it over?” with “Yes”, “No”, “Always”
        T->>R: gate before the first words
        R-->>T: Asked
        T-->>P: nothing of its own: the question is the answer
        P->>O: “Yes”
        O->>W: the work starts for the agent
    else Begun (full mode, or “agent, …” by name)
        R->>W: start the work for the agent
        T->>R: gate
        R-->>T: Begun(work)
        T-->>P: “Handed to the agent: “…”. I will say when it is done.” and the work's card
    else Free
        T->>R: gate
        R-->>T: Free
        T-->>P: Thinking's own answer
    end
```

The ladder, top first. The first step that knows answers.

```mermaid
flowchart TD
    phrase["A phrase or a batch of events"] --> a{"1. Names an executor? (“agent, …”, the chat's own agent)"}
    a -- yes --> pick["The pick"]
    a -- no --> b{"2. The home's words (“Always”)?"}
    b -- yes --> pick
    b -- no --> c{"3. A quick hand of the place? (an app waiting for its key is not one)"}
    c -- yes --> pick
    c -- no --> d{"4. Is there an executor besides ours?"}
    d -- no --> def["Thinking takes it"]
    d -- yes --> e["Sense route: the Sense seat (the fast model), a small model later"]
    e --> f{"A watch, a reminder, a rhythm?"}
    f -- yes --> def
    f -- no --> pick
    pick --> pol{"The policy"}
    pol -- "cheap, sure" --> act["Act"]
    pol -- "noticeable, careful mode" --> ask["Ask the person"]
    pol -- "a hint" --> hint["A line for Thinking's next round"]
```

## 3. The background lane: the inbox, the worker, the clock

An event is written down before it is handled, so a stop loses nothing. One turn per key at a time: what came during
a turn goes together into the next one.

```mermaid
flowchart TB
    subgraph sources["Sources"]
        direction LR
        tg["Telegram bot"]
        mcp["/mcp/home (an agent)"]
        res["A work's result or question"]
        app["An app's event"]
    end

    subgraph clockbox["The clock: one tick of 15 s"]
        timers[("agent_timers: once, every, watch")]
        riders["Apps' rhythms, delayed commands: their own rules"]
    end

    inbox[("agent_inbox: pending → taken → done / waiting / failed")]
    worker["The worker: one turn per key, at most 4 at once (2 on a station), batch of 20"]
    who{"Who answers?"}
    named["The executor the events name / the chat's own"]
    rd["Dispatcher"]

    subgraph executors["Executors"]
        th["Thinking (background turn)"]
        ag["The agent: a work with no folder"]
        ap["The app's code"]
    end

    outbox[("agent_outbox")]

    tg --> inbox
    mcp --> inbox
    res --> inbox
    app --> inbox
    timers -- "the time came: an event" --> inbox
    inbox -- "signal" --> worker
    worker --> who
    who -- "named" --> named
    who -- "nobody named" --> rd
    named --> th
    named --> ag
    named --> ap
    rd --> th
    rd --> ag
    th -- "follow_up, watch, every, change_timer" --> timers
    ag -- "through /mcp/home" --> timers
    th --> outbox
    ag --> outbox
    ap --> outbox
```

- **A restart:** a `taken` row goes back to `pending`; an `at_most_once` one (an app's code, an outward act) fails with
  a line to the person; a `waiting` one keeps waiting for its answer.
- **The same watch is not set twice in a chat:** `watch` names the watches that are on, and the model changes one
  (`replace`) or adds another thing's (`also`). A regular task of the same name neither: `every` names the one that is
  on, and `change_timer` gives any timer another time or other words where it stands, with its id and its runs.
- **Whose timers a tool reaches** (`Reach` in `clock/tools.rs`): an agent its own; the face, for a person, those of
  their chain, whoever set them, and those said into this chat; for the household's voice and an admin, all the face
  set.
- **A timer's title** is what the chat, the Schedule and the agent's work show; the task is what the executor reads.

## 4. The outbox: what the home says first

Rules A decide in order; then the judge (`speak`) may only make an item quieter.

```mermaid
flowchart TD
    item["An item: why = asked / question / result / news / offer"] --> r1{"The same item twice?"}
    r1 -- yes --> dropped["Dropped"]
    r1 -- no --> r2{"Asked for a time (“remind me at 7”)?"}
    r2 -- yes --> sendt["Goes at that time"]
    r2 -- no --> r3{"A question?"}
    r3 -- yes --> sendq["Goes (in quiet hours: chat and phone only)"]
    r3 -- no --> r4{"The agent's freedom: “Only when I ask”, “When it matters” (5 a day), “More often” (10)"}
    r4 -- "not allowed" --> dropped2["Dropped: “Not said. Only when I ask”"]
    r4 -- allowed --> r5{"Quiet hours (23:00–8:00) or “Do not disturb”?"}
    r5 -- yes --> held["Held: “Put off. Quiet hours”. The morning brings one summary per agent. The island shows no “Done” of it either"]
    r5 -- no --> r7{"Fuses per source"}
    r7 -- over --> chatonly["Chat only"]
    r7 -- ok --> judge{"Sense judge speak (result, news, offer only)"}
    judge -- say --> chan["The channel by urgency: now → aloud near the person, next_talk, whenever → chat"]
    judge -- later --> held
    judge -- merge --> merged["Into one message with the person's other held items"]
    judge -- quiet --> quiet["The chat with no sound: “Kept quiet”, “This should have been said”"]
```

Every item is written down, the held and the dropped with their reason: the agent's sheet shows them in “What the agent
said by itself”.

## 5. The agent's machine on a Mac

The agent lives in its own Linux machine (Virtualization.framework). The machine has no network card: one vsock line
to DuoWave is all it has. No key of an outside service is inside.

```mermaid
flowchart LR
    subgraph macos["The Mac"]
        subgraph app["DuoWave app (the hub, port 7780)"]
            link["agent_link: tasks to the agent (OpenAI-compatible chat)"]
            doorx["The door: only /agent/v1/… and /mcp/home, with the agent's key"]
            proxy["Internet proxy: no home network, no stations, no hub, each host to a log"]
            model["Model door /agent/v1: Model puts the real key, Spending, the day budget"]
            homeline["/mcp/home: say, notify, ask_yes_no, desk_card, timers, recall/remember"]
            ctl["Supervisor: start, clock, stats, restart after a crash"]
        end
        folders["~/DuoWave/Agent and ~/DuoWave/Projects"]
        keychain["Keychain: the master key"]
    end

    subgraph vmx["The agent's machine (Linux, no network card)"]
        api["The agent's API :8642 (Hermes or FreeHand behind an OpenAI-compatible door)"]
        relay["Relay on 127.0.0.1"]
        control["agent-box/control :1024 stop, restart, time, ping, stats"]
        share["/Agent, /Projects (virtiofs), the agent's home"]
    end

    providers["Model providers"]
    web["The internet"]

    link -- "vsock 8642" --> api
    relay -- "vsock 7781" --> doorx
    relay -- "vsock 3128" --> proxy
    ctl -- "vsock 1024" --> control
    doorx --> model
    doorx --> homeline
    model --> providers
    proxy --> web
    folders --- share
    keychain -.- model
```

| vsock port | Way | What |
|---|---|---|
| 8642 | DuoWave → the machine | the agent's OpenAI-compatible API, with a key DuoWave made |
| 7781 | the machine → DuoWave | the door: the model (`/agent/v1/…`) and the home line (`/mcp/home`) |
| 3128 | the machine → DuoWave | the internet proxy (`HTTPS_PROXY` inside) |
| 1024 | DuoWave → the machine | `control`: stop, restart, time, ping, stats |

## 6. Two boxes, one contract

Both boxes keep the same outside: the agent answers OpenAI-compatible chat on 8642 and `GET /v1/models` says it is
ready, so `agent_link` needs nothing per box. One machine runs at a time; the setting `agent_box` picks it.

```mermaid
flowchart TB
    subgraph hermes["Hermes (“The full agent with a browser”), the default"]
        h1["Hermes 0.23.5, release agent-box-2"]
        h2["RAM 2 GB, disk 3.6 GB"]
        h3["Approvals: dangerous commands wait for “yes”"]
        h4["Restarts when the MCP servers change"]
    end
    subgraph light["The light box (“Light agent”)"]
        l1["FreeHand, release agent-box-light-1"]
        l2["RAM 700 MB, disk 600 MB"]
        l3["Commands only: “Allow” fixed"]
        l4["Needs a strong cloud model"]
    end
    contract["The contract inside the image: /duowave/box.json, /duowave/start, policy in /etc/duowave"]
    hermes --- contract
    light --- contract
    contract --- descr["In DuoWave: one descriptor per box (own_agent/boxes.rs): files and sha256, RAM, disk, folders, approvals"]
```

How a new box build gets to a Mac:

```mermaid
flowchart TB
    src["agent-box/hermes or agent-box/light, the shared kernel"] --> tag["The owner pushes a tag: agent-box-n or agent-box-light-n"]
    tag --> ci["CI agent-box.yml: checks VERSION, builds aarch64 and x86_64"]
    ci --> rel["GitHub release of that tag: one file per processor"]
    rel --> pin["Sizes and sha256 pinned in own_agent/boxes.rs, with the DuoWave release"]
    pin --> dl["The Mac downloads the box when it is switched on, checks sha256"]
    dl --> unpack["agent/hermes/box or agent/light/box: kernel and disk"]
    unpack --> clone["root.img: an APFS clone of the release disk, costs only what the machine writes"]
    clone --> run["The machine starts, the agent's home stays across updates"]
```

## 7. One example end to end: the agent's own timer

“agent, set yourself a timer in 2 minutes: check the bitcoin price” (hand checks 41 and 48).

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant T as Thinking
    participant R as Dispatcher
    participant W as Works
    participant A as Agent (machine)
    participant H as /mcp/home
    participant C as Clock
    participant I as Inbox + worker
    participant O as Outbox

    P->>T: “agent, set yourself a timer in 2 minutes…”
    P->>R: the same phrase
    R->>R: the address names the agent
    R->>W: work 1 for the agent
    T-->>P: “Handed to the agent: “…”. I will say when it is done.”
    W->>A: the task (vsock 8642)
    A->>H: follow_up(2m, task, title “Bitcoin price”)
    H->>C: a timer owned by the agent
    A-->>W: “Timer set”: work 1 done
    Note over C: two minutes later, the clock's tick
    C->>I: a timer event, named for the agent
    I->>W: work 2, titled “Bitcoin price”
    W->>A: the task, with the wake card
    A-->>W: “Bitcoin is now …”
    W->>O: the agent's own news
    alt Quiet hours
        O-->>P: held till the morning's summary, no “Done” over the windows
    else Day
        O-->>P: the chat, and aloud when it matters
    end
```

## Where the code is

| Part | Code |
|---|---|
| The inbox and the worker | `crates/duowave-brain/src/inbox/` |
| The clock and its tools | `crates/duowave-brain/src/clock/` (`tools.rs`, `connector.rs` for Thinking) |
| The outbox, rules A, the judge | `crates/duowave-brain/src/outbox/` |
| Dispatcher | `crates/duowave-brain/src/dispatch/` (`ladder.rs`, `policy.rs`, `cards.rs`) |
| Sense | `crates/duowave-sense/`, Thinking's steps in `crates/duowave-brain/src/thinking/sense.rs` |
| The gate in Thinking's turn | `crates/duowave-brain/src/thinking/turn.rs` |
| The agent's events (timers → works) | `crates/duowave-brain/src/talk/agent_events.rs` |
| The home line | `crates/duowave-apps/src/mcp/home_line.rs` |
| Tasks to an agent | `crates/duowave-apps/src/mcp/agent_link.rs`, the model door `agent_model.rs` |
| The machine, the boxes, the door, the proxy | `crates/duowave-pc/src/own_agent/` |
| The box images | `agent-box/` |

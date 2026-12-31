# Sessions a person begins in a program by hand

How DuoWave hears a session of Claude Code or Codex that a person began in their own terminal, answers it, stops it and
goes on with it, and how a program's own sign-in is opened. As it stands on 26.12.2026. The plan with the reasons and the
measurements: agent-sessions. The contract of a work system:
work-systems. The tasks DuoWave starts itself (`works/harness`, `works/runner.rs`) are another
part and are not described here, except their wait for a sign-in.

## 1. The picture

```mermaid
flowchart LR
    subgraph prog["The program, in the person's terminal"]
        s["A session"]
        h["Our plugin's hooks"]
        w["The hook that waits after a turn"]
    end
    subgraph sys["works/plugs/sessions (one system for every program)"]
        card["The card<br/>which event is which moment"]
        tongue["The translator<br/>how an answer is written"]
        core["Sessions, questions, words, a stop, an end"]
    end
    subgraph brain["duowave-brain: the talk layer"]
        works["The works"]
        aloud["talk/aloud.rs<br/>said after 15 s"]
    end
    out["Voice · screen · phone<br/>(know no program)"]
    s --> h -- "an event" --> card --> core
    core -- "an answer" --> tongue --> h
    core -- "words for an idle session" --> w --> s
    core -- "goOn: the program's own command" --> s
    core <--> works --> out
    works --> aloud --> out
```

- **The card** (`card.rs`, the block `sessions`): data. Which of the program's events is which moment (`opened`, `prompt`,
  `before`, `after`, `after_failed`, `asks`, `turn_end`, `turn_failed`, `interrupted`, `gone`, `nothing`), which tool asks a
  choice or shows a plan, which error is a limit or a lost sign-in, and the command lines to list, open, tell and go on.
  Claude Code's is `claude-code.json`, in the app. Another program's comes from the store and is checked twice by the same
  rules: `duowave-apps/src/plugins/sessions_block.rs` here, `tools/check.mjs` in the catalog.
- **The translator** (`translate.rs`, the trait `Tongue`): code. How «yes», «no», a chosen option, words on the way and a stop
  are written for the program, and its plugin. The default is Claude Code's form, which others took over; `codex` overrides
  what differs.
- **The brain** knows sessions only as works of a system. It got four things for this, all by adding:
  `SystemEvent::Answered`, `Question.aloud_after_ms`, `Can.goes_on`, `Can.stops_next` (a stop is taken at the next step, so
  it is said so).

**A new program** is a card and, when its answers differ, a translator. Nothing in voice, screen or phone.

## 2. Two marks, and never one from the other

- `Seen.outside`: who began it. Begun by the person: quiet unless a question blocks it or they asked to watch it; it works in
  their folder; the program asks for rights.
- `Can` and what the session's plugin can do: what may be offered. A session with an old plugin takes words only at a turn's
  end.

A session the person began, closed and went on with through DuoWave stays «yours» and in the same folder.

## 3. What happens, step by step

| The person | What goes on |
| --- | --- |
| answers a question in DuoWave | the waiting hook is answered with the program's words for it, and the dialog in the terminal closes |
| answers it in the terminal | no hook tells of it. It is seen by what follows: the step ran, the turn went on or ended (`asks.rs`). The question goes everywhere |
| does nothing for 15 seconds | the question is said aloud where the person spoke last: the computer's voice or a speaker. On a phone it is only shown (section 4) |
| adds words during a turn | they go with the next step's answer, or keep the turn from ending when no step came |
| says «стоп» | the next step is refused and the turn ends. A command already running goes to its end |
| adds words after a turn, the terminal open | the hook that waits in the session (`wait.sh`) ends with them and wakes it. At most eight in a row: the program's own guard |
| adds words after a turn, the terminal closed | the program's own command goes on with the session in the background, in the same folder (`going.rs`) |

What is said to the session is a fact, not an order: `The person said through DuoWave: …`.

**The talk of a session's task is the session's**, also when its turn is over and also when it is closed: words written or
said there go into it, never to the home's Agent, who has another machine and none of its files. Only a name in the words
(«скажи Агенту, …») sends them elsewhere (`session_of`, `talk/address.rs`). The head of the task has «Открыть в «Claude
Code»» for the same session, whatever ran in the task after it (`opens`, `talk/task_routes.rs`).

What the button does depends on where the session is (`show`, `sessions/mod.rs`):

| The session | What happens |
| --- | --- |
| open in a terminal | the app it is open in comes forward: Terminal, Tabby, Claude, by the farthest parent of its process (`bring_forward`, `platform/terminal.rs`). On a Mac only. With several tabs the person picks the tab |
| the same, on Windows, on Linux or inside tmux | «Сессия ещё открыта там, где её начали. Продолжите её там.» |
| in the program's own service | a new terminal window joined to it |
| closed | a new terminal window that goes on with it, in its folder |

**A session open in a terminal is never touched by a second copy** when no hook waits in it: DuoWave says it is to be gone on
with there.

**A session DuoWave does not hear**: begun before the plugin was installed, or with no plugin at all. Only the program's own
list shows it, so it is watched and nothing more. It takes no words and its questions are not said. Words written in its own
talk are answered with why, and nobody else takes them unless the person names who (`unheard_in`, `talk/address.rs`;
`why_no_words`, `sessions/mod.rs`). When the list says it waits for its person, its line is «Ждёт вашего ответа в терминале»,
never the program's own words, and the line goes when the wait does (`poll`, `talk/systems.rs`).

## 4. A question, from the program to the person and back

Three kinds of question come from a session: a right to run a step («Bash: npm test»), a choice with options, a plan to
approve. All go one way.

```mermaid
sequenceDiagram
    participant P as The program (its terminal)
    participant S as sessions/asks.rs
    participant W as The talk layer (the work's question)
    participant V as Screen and phones
    participant A as talk/aloud.rs
    P->>P: shows the question in its terminal
    P->>S: the hook «asks», and waits for up to 570 s
    S->>W: Question, aloud_after_ms = 15 000
    W->>V: shown at once, with buttons
    alt answered in the terminal
        P->>S: the step ran, the next one began, or the turn ended
        S->>W: Answered: the question goes everywhere, nothing is said
    else answered on the screen or the phone
        V->>S: yes, no, an option, own words
        S->>P: the hook's answer, the terminal's dialog closes
    else 15 seconds and no answer
        A->>A: where was the person heard last?
        A->>V: said once by the computer or a speaker, which then listens
        V->>S: the answer by voice
        S->>P: the hook's answer
    else no answer at all
        S->>P: nothing is decided, the terminal keeps asking
    end
```

**Why aloud at all.** The program stands still until it is answered. A person at the terminal sees the question there and
needs no voice. A person who gave the task and went to the kitchen sees neither the terminal nor the screen, and comes
back to a task that stood all that time. So the voice is the last way, not the first: 15 seconds (`ALOUD_AFTER`) are for
the one who sits there.

**What is said.** The screens show the step as the program wrote it. The voice says what it does (`talk/said_step.rs`,
`Question.said`), and then how to answer: «Разрешить?», or what a dangerous one asks for.

| The step | The words | Who makes them |
| --- | --- | --- |
| changes or reads a file, opens a site, uses a tool | «Claude Code хочет изменить файл akula.md.» | code, from a ready phrase, with a name and no path |
| a command | «Claude Code хочет скопировать akula.md в домашнюю папку.» | the fast model on the seat «Чутьё», while the 15 seconds go |
| a command with no model, no answer in 4 s (`WAIT`), an odd answer, or more than 1500 characters | «Claude Code хочет выполнить команду в папке tes.» | code |

The model gets the command with keys and passwords cut out (`course::redact`), the folder and the program's own note, and
decides nothing: whether a step is dangerous is read by code from the command itself. A sentence in another language, with
code in it, too long or ending with a question is dropped for the ready phrase.

**In which language.** The one the person talks with the home now: of their latest phrase, wherever it was said, else the
home's. It is taken at the moment of the question, not when the session began (`lang_of_work`). A phrase the
microphone heard by itself counts only once the open window took it: a noise read as «Yeah.» is no language of the
person's (`turn_in`, `sure_lang`). The same for the first
words after a phrase: words of the model in another language than the phrase's are not said (`first_words`).

**The switch.** «Вопросы программ вслух» under «Голос» (`TalkVoice.program_questions`), on as it comes. Off, a question the
program shows in its terminal is only on the screens. Questions of tasks DuoWave gave are not touched by it.

**When nothing is said:**

- «Вопросы программ вслух» is off, or «Отвечать голосом» is;
- it was answered in those 15 seconds, wherever;
- the person spoke on a phone within the last hour: the phone shows it;
- the computer's person is in a call on their phone now: the phone shows it, and it is not said into the call;
- it is a quiet hour, or «Не беспокоить» is on: the outbox's rules hold the voice, and the question stays on the screens.
  One exception, the same as for results (voiced-results): the person said something to this
  very task by voice no more than 10 minutes ago, or talks with that device now. They are awake and wait for it;
- it was said once already. It is not repeated, and stays on the screens while the hook waits.

**What counts as said.** «Журнал» says that the question was said aloud only when it sounded to its end. Shown as a
notification, cut or let go, it has the reason «not heard» there (`question_told`, `question_unsaid`).

**Where it is said:** the speaker the person spoke to within the last hour, else the computer's own voice, else, on a hub
with no voice of its own, a speaker. The device then waits for the answer, as after any question of a task.

**Two cases with no 15 seconds.** The second and later questions of one choice are said at once after the first was
answered here: the person is talking with DuoWave already. A session that DuoWave goes on with in the background has no
terminal to look at, so its question is asked as any other task's.

**An answer in the terminal** is told by no hook. It is seen by what follows (`answered_there`): the step the question was
about ran, the same agent began another step more than 2 seconds later, or the turn ended or a new one began.

**A dangerous step** (`dangerous()`: `git push`, `rm -rf`, `sudo` and the like) is of the level «самое опасное»: on the
person's own computer, with no machine around it. It is said aloud too, but with the settings of a new home a voice cannot
allow it: the window at home, the pill or an unlocked phone does (dangerous-yes).

| Time | Where it is set |
| --- | --- |
| 15 s until it is said aloud | `ALOUD_AFTER`, `sessions/asks.rs`. The switch above turns the voice off, the time has no setting |
| 4 s the model has to put a command in words | `WAIT`, `talk/said_step.rs` |
| 570 s the hook waits; 120 s with an old plugin | `ASK_WAIT`, `ASK_WAIT_OLD`, `sessions/mod.rs` |
| 1 hour «where the person is» holds | `LATELY`, `talk/aloud.rs` |
| 10 minutes the person who spoke to the task by voice waits for it, at night too | `WAITED`, `talk/windows.rs` |
| 2 s until another step means «answered there» | `MOVED_ON`, `sessions/asks.rs` |

**An example.** Claude Code is asked for tests in the terminal, and the person goes to make tea. It asks «Bash: npm test».
The question is on the screen and the phone at once. After 15 seconds the kitchen's speaker, which the person spoke to
ten minutes ago, says «Claude Code хочет запустить тесты проекта. Разрешить?». «Да» goes back to the hook, the dialog in the terminal closes and the tests run.

## 5. Who may

**DuoWave holds nothing itself in a session begun by hand** (the owner, 27.12). The program has its own rules and asks by
them; DuoWave passes on its questions, the answers and the person's words, and a «стоп» the person said here. No folder's
rule and no watch rule stops a step there: an unusual one is marked in the event log (`done: marked`) and nothing more.
Runs DuoWave began keep the limits of their folder and the watch rules, as before.

Only the home's admin answers, stops and goes on, by the common rules of dangerous-yes. A
dangerous step is allowed where those rules allow it. No answer within the hook's time leaves the question to the terminal.
`bypassPermissions` never goes on: such a session goes on in `default`.

**A program that gets no tasks** («Ничего не поручать» in «Программы с ИИ», `talk/turned_off.rs`) still has its sessions by
hand heard here: the setting is about tasks DuoWave gives, not about what the person does themself. While such a session
goes on, «скажи Claude Code, …» is read the usual way, for it may be meant for the session. A new task that comes of the
phrase is asked about first: «Claude Code выключен. … Сделать без него?».

## 6. The plugin

`plugin.rs` writes it into DuoWave's data folder as a local marketplace, with this gateway's port and the system's own key
in files only the person reads. The person installs it by a button or by the commands shown; DuoWave never edits a
program's settings. Each hook names its version in a header, so an old plugin in an old session is known. A new version is
needed for each change of the hooks (`PLUGIN_VERSION`, `CODEX_VERSION`). Without DuoWave the hooks fail quietly.

**Claude Code knows one DuoWave at a time.** With two on a computer its sessions tell the one whose plugin was put in last.
Whose it is, DuoWave reads from Claude Code's own records (`plugin::claude_plugged`) and changes nothing there. A session
that is not heard is refused with its true reason, one word for the person and for the agent (`why_not_heard`): another
DuoWave has the plugin, the session began before the plugin, or there is none. «Подключить сюда» takes the other one's plugin
out and puts this one's in, by Claude Code's own commands. The other DuoWave hears no session after that.

Codex takes only commands as hooks, is installed inside itself (`/plugins`), and each new or changed hook is trusted there
(`/hooks`). It is written from its documentation and was never run against the real program.

## 7. The program's own sign-in

`works/signin.rs`. A card names it (`signin.own`), Claude Code's is `auth login`. «Открыть вход» opens a terminal on the
computer where the program lives, with the program's own command. DuoWave sees no password, code or token; it asks the
program whether it is signed in.

```mermaid
stateDiagram-v2
    [*] --> Waits: the agent is signed out (before the start, or refused on the way)
    Waits --> Waits: asked every 5 s for 10 minutes, then once a minute
    Waits --> Waits: no terminal opened, the person is asked again
    Waits --> Goes: signed in, or «Продолжить»
    Waits --> Stopped: «Стоп»
    Goes --> Ends: refused again right after a sign-in
```

The same for a work on another computer of the home: `helpers/remote_works.rs` carries the wait and the verb `signin`.

## 8. The event log

Kinds that were there: `work.question`, `work.answer`, `work.state`, `work.end`, `step.tool`, `step.end`
([course.md](course.md)). An answer given in the terminal is a `work.answer` too, with `how: seen` and `change: elsewhere`. The sign-in has none of its own.

## 9. The addresses

- `POST /api/v1/work-systems/{id}/hooks`: a session's event, by the system's key. `POST …/wait`: the hook that waits.
- `GET /api/v1/work-systems/{id}/plugin`, `POST …/plugin/{install,remove,update,move}`.
- `GET|POST /api/v1/harnesses/{id}/signin`: whether it is signed in; open the sign-in.

## 10. How to check it

- Tests: `cargo test -p duowave-pc --features pc sessions`, `signed_out`, and in the brain `session`.
- The bench: the real Claude Code with a home, a config and a test key of its own, a pretend model on 127.0.0.1 and this
  gateway on another port. Never a person's account, never the live DuoWave. What it showed stands in the plan.

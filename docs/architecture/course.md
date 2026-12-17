# The event log and the course

One table, `course_events`, holds what happened in the home that someone may want to look back at: a phrase, the
route «Распределитель» chose, «Чутьё»'s verdict, a model call, a work's start, its runs' steps, a handoff to another
system, a lesson used, a message the outbox sent or held, an app's call through «Связи». Every event carries the
**course** it belongs to: the id made at the door where it began, carried through everything it caused. So a work's
page reads one story from the phrase to the end, through every system the work went to.

Rule 4 of [ARCHITECTURE.md](../ARCHITECTURE.md#four-rules) makes this the one place for history. The plan and its
reasons: plans/course-and-lessons.md.

## The parts

| Part | Where |
|---|---|
| The table, the `course` columns, `works.from_work` | `gateway/migrations/0026_course.sql` |
| The writer `CourseLog`, the course id, the doors, the task's course | `crates/duowave-base/src/course/mod.rs` |
| The kinds, each with its line | `crates/duowave-base/src/course/kinds.rs` |
| How an event is known | `crates/duowave-base/src/course/how.rs` |
| No secrets, nothing long | `crates/duowave-base/src/course/clean.rs` |
| The SQL: write, read, keep, thin | `crates/duowave-base/src/course/store.rs` |
| The reader API | `crates/duowave-brain/src/courses.rs` |
| «Что было» on a work's page and in the requests journal | `panel/src/screens/work-course.tsx` |

## The writer

`db.course().write(Event)` from any floor: the log lives inside `Db` on the base floor, so nothing reaches upward. A
write only queues; a task started in `App::start()` (`course::spawn_flusher`) writes the queue once a second in one
transaction and keeps the size hourly. Dropping the `Db` writes what waits. A full queue (2000 events) drops the oldest
`step.*` first and then writes one `log.dropped` with the count. A reader (`course::read`) writes what waits first.

Before queuing, the writer cleans the event (`clean.rs`): a data field named like a secret (`token`, `api_key`,
`password`, `cookie`…) with a text in it goes; a text shaped like a key (`sk-…`, `vgw_…`, `ghp_…`, `xox…`, `AKIA…`,
`AIza…`, a JWT, a PEM private key, `Bearer …`) becomes `[secret]`; the line is cut to 500 characters, the data to 4 KB.
Numbers stay: `tokens_in` is a count, not a token.

An event is short. The whole of a thing (a run's raw output, a long answer, a file's diff) stays where it is, and the
event points to it by `ref`: `requests:<id>`, `deals:<id>`, `steps:<work>/<n>#<seq>`, `bus:<seq>`, `sense:<id>`.

## The course

`c-<12 hex>`; `none` for an event that belongs to no beginning (a system's own). Where it is made and how it travels:

- **A request.** `requests::begin_in` takes the task's course or makes one, stores it in `requests.course` and, unless
  the request only speaks, opens the device's **door** for 15 minutes (`CourseLog::open`). What starts on that
  device in that time (a work begun by the hands, a model deal) belongs to the same course (`CourseLog::door`,
  `now_of`).
- **A work.** `Works::create` takes the device's door, else the task's course (`course::current()`), else a new one,
  and stores it in `works.course`. A handoff's new work keeps the course and sets `from_work`.
- **The inbox.** An event's course is the task's, else its work's (a `work-<id>` key), else a new one. The worker runs
  each turn inside `course::scope(course, …)`, so everything the turn causes (a model call, «Чутьё», the outbox)
  reads it with `course::current()`.
- **A deal.** The deal's own, else its work's, else the device's door, else `none`.
- **The computer's runs.** `course::work_of_target` finds the work a run belongs to and its course.

`course::course_of(db, Owner, id)` reads the course of a request, a work, an inbox or outbox row, or a deal.

## How an event is known

`how` says where the event's words come from, so the panel and the night trust them as much as they deserve:

| `how` | Means |
|---|---|
| `said` | a person said or typed it |
| `seen` | the hub saw it happen (a state, a tool call it ran, a delivery) |
| `told` | a system or a model said it of itself (a run's line, a provider's numbers) |
| `guessed` | a model guessed it («Распределитель», «Чутьё», a proposed lesson) |
| `given` | an app or a package gave it |

A memory record's source maps with `How::of_memory_source`: voice and panel are `said`, a package `given`, the rest
`guessed`.

## Keeping

On a computer 30 days and at most 200 MB, the oldest first; on a station (feature `station`) 2000 events. Plain
`step.*` events older than 7 days are thinned (`course::thin`, hourly with the keeping, so it does not wait for the
night being on): a refusal, a limit, a question, a run's start and end and a failed tool stay. The log never goes into the settings package and never leaves the hub, except through the
export and as the marker in a handoff's brief.

## Reading

`GET /api/v1/courses/{id}?after=<id>` reads a course; `GET /api/v1/courses?work=<id>`, `?request=<id>` or
`?folder=<id>&limit=` finds one. Both answer `{course, events, works, next, names}`: events by time, the works the course went
through in the order they began, and `next` for the following page (2000 events a page). The journal's right is needed;
the admin (or whoever may change the settings) reads any course, a person the courses their own phrases began.

The events are the story people read: the kinds `course/kinds.rs` marks `Shown`; a `Hidden` one (the system's own:
`pick`, «Чутьё»'s checks and lessons, an agent's readiness, the export's and the writer's troubles) stays in the log and
out of «Шаги». `names` gives the systems and agents the events name by the names people read (as «Кто ведёт» names
them). The panel names every shown kind in each of its languages, which its check holds (the hand check of 11.12,
N40).

## Who writes what

The register. A part that starts writing events adds its line here; a new kind goes to `course/kinds.rs` with its line
first.

| Part | Kinds | Where in code |
|---|---|---|
| Requests | `phrase` (`who` the person or `household`, at the request's start; data `device`, `kind`, `via`, `activator`: word, button, answer or text, `why`, `thread`, `language`), `answer`, `request.end` (`ref` to `requests`) | `crates/duowave-ears/src/requests/service.rs` |
| Router | `model` (seat, provider, model, place, tokens, ms, outcome; `ref` to `model_deals`) | `crates/duowave-brain/src/router/deals.rs` |
| «Чутьё» | `sense` (`how` = `guessed`; data `question`: route, speak, shape or command, `pick`, `p`, `by`, `ms`, `acted`, `about`, `detail` (cut to 1 KB: `shape`'s recipe, missing parts, set and data, `command`'s name), `lang`, `device` (a phrase's), `top` (the option the numbers favoured when no pick stood); `ref` to `sense_journal`) | `crates/duowave-sense/src/sense/journal.rs` |
| «Распределитель» | `route` (`guessed` unless the executor was named) | `crates/duowave-brain/src/inbox/worker.rs` |
| «Кто берёт задачи» | `route` when a task went past agents away (`seen`; `work`, `system` the taker, `text` «<taker>, потому что <away> не на связи»; data `executor`, `skipped`, `why`: away, `kind`: agent) | `crates/duowave-brain/src/talk/systems.rs` |
| Inbox | `inbox.in`, `inbox.taken` | `crates/duowave-brain/src/inbox/mod.rs` |
| Outbox | `outbox.sent`, `outbox.held` | `crates/duowave-brain/src/outbox/mod.rs` |
| Works | `work.start`, `work.state`, `work.question`, `work.answer` (a question's answer once, as the person gave it: text the option or their words, data `reply`; hand check of 11.12, N40), `work.end` (data `outcome`, and `end` when a person ended it: `handback` for «Ответить быстро», hand check of 11.12, finding 15) | `crates/duowave-brain/src/talk/layer.rs` (`course_event`, the reply from `ended_answered`) |
| A sheet before an action | `work.outcome` (the hub's first word `allowed`, `done`, `failed`, `declined`, `none`, `opened`, `saved` with `ask` and `error`, who duowave, how seen; the agent's `tail`, who the system, how told); `work.question` gets `wants`, `sum`, `yes` | `crates/duowave-brain/src/talk/layer.rs` (`sheet_ended`, `sheet_tail`), from `SystemEvent::Settled` and `Tail` of `home_line.rs`, `agent_link.rs` |
| A thing a work made (agent-first, stage 3) | `work.made` (`who` the work's system; how=seen; `work`, `system`, `text` the thing's title; data `kind`: widget, game, theme, app, skill; `id`: the draft's, or the skill's name) | `crates/duowave-brain/src/talk/layer.rs` (`course_event`, on `TalkLayer::made`) |
| The plan of a work (projects-board, stage 1) | `work.plan` (how=seen for the harness's own plan, one carried from the work before and the hub's entry; told for the agent's `task_plan`; `work`, `system`, `text` the entry that became current; data `from`, `done`, `total`, `entries` cut to 80 characters with their states) | `crates/duowave-brain/src/talk/layer.rs` (`course_event`, on `TalkLayer::plan_set` of `talk/plans.rs`) |
| The projects board (projects-board, stages 2–3, 6) | `project.change` (how=said by a person, told by an agent; `who`; data `thread`, `field`: leader, rule, paused, folder, sub, shared; `from`, `to`), `work.rule` (how=said; `who`; `work`; data `rule`: ask.send, ask.publish, aloud, timer (stage 6: the task's own timer); `on`), `work.state` to paused and back (how=said, `who`; how=seen, who duowave, when a gate outlived its wait), `work.question` with `entry` and `gate`, `work.answer` with change `later` («Не сейчас»; the gate stays) | `crates/duowave-brain/src/talk/chat.rs` (`project.change`), `talk/rules_line.rs` (`work.rule`), `talk/pause.rs` (pause and resume), `talk/gates.rs` (`put_off`), `talk/publish.rs` (the gate `publish`), `talk/board_routes.rs` (`own_timer`, through `rules_line::audit`), through `layer.rs` (`course_event`) |
| Where a thing is made (agent-first, §11) | `work.project` (how=told; who=agent-…; `work`; data `project`, `title`): the agent's task that leaves files was put into a new project by `project_start`; `project.change` with field `rules` (how=told, who=agent-…) when `project_way` keeps the person's choice as `rules.make` | `crates/duowave-brain/src/talk/chat.rs` (`start_project_for_agent`, `set_way_for_agent`), called from `crates/duowave-apps/src/mcp/home_line.rs` |
| What is made so far (projects-board, stage 5) | `work.made` with kind `branch` (how=seen; `work`, `system`; `text` and data `id` the branch's name), once a folder work's branch is fetched into the folder | `crates/duowave-brain/src/talk/folder_card.rs` (`folder_made`), through `layer.rs` (`course_event`) |
| A work with a time (agent-first, stage 2) | `work.waits` (`who` the person; how=said; `work`, `system`, `text` the time on the home's clock; data `due_at`, `from`: face or phrase), `work.due` (`who` duowave; how=seen; data `due_at`, `late_ms`, `started`) | `crates/duowave-brain/src/talk/due.rs` |
| A work's spoken lines | `line.dropped` (`who` duowave; how=seen; `work`, `system`, `text` the line; data `device`, `reason`: old, newer_work, newer_line, changed, unsaid_again or busy, `missed`: why it was not said in time) | `crates/duowave-brain/src/talk/ready.rs` (`late_line`, `say_on_station`) |
| The open window (agent-first, stage 4) | `window.taken` (`who` the person; how=seen for a rule, a closing word or the brain's question, guessed for the reader; `work` the work whose result was said last on the device; `text` the phrase; data `device`, `to`: rules, close, brain, work or face, `act` the reader's, `why` what opened the window), `window.dropped` (the same; data `device`, `why`: noise, unread or no_reader, `after`) | `crates/duowave-brain/src/talk/window.rs` (`decided`) |
| Where the words go (agent-first, stage 5) | `pick` (`who` the person; how=seen for a rule, guessed for a model; `work` the work the words went to; `text` the phrase; data `by`: sense, face, reader or rules, `to`: new, a work's id or none, `p` when a model gave one, `ids` the works the device's picture showed, `why`: cut, no_work, unknown_work, no_words, nothing_open or continues, `device`, `work` the work a new task began — then the event's `work` too), `pick.moved` (stage 7: the device's last words moved by a correction («нет, это к …») the face or the reader sent elsewhere within two minutes; `who` the person; how=said; `work` where they went now; `text` the phrase first picked; data `device`, `from`, `to`, `began`, `was` who picked first, `by` who moved them, `said` the correction), `offer.open` (`who` duowave; how=seen; `text` the offer as said; data `device`, `task`, `for_ms`, `continues`), `offer.answered` (`who` the person; how=said; `text` the bare yes or no; data `device`, `answer`, `expired`, `age_ms`) | `crates/duowave-brain/src/talk/address.rs` (`picked`, `offered`, `offer_replied`), called by `talk/work_tools.rs` (`work_start`, `work_add`), `talk/reader.rs`, `first.rs` and `thinking/mod.rs` (a bare reply over a cut answer) |
| No «done» without a receipt (agent-first, stage 6) | `receipt.missing` (`who` duowave; how=guessed; `text` the face's answer; data `claim` in «Чутьё»'s words, `receipts` (`call`, `ok`, `why`: error, refused or not_run, `result` cut), `ms` the check's, `mode`: live or shadow, `device`, `said` the sentence that took it back, or null) | `crates/duowave-brain/src/thinking/receipts.rs` (`after`), called by `thinking/turn.rs` |
| A turn never ends in silence (hand check of 11.12, finding 13) | `answer.empty` (`who` duowave; how=seen; `text` the phrase; data `receipts` (`call`, `ok`, `why`, `result` cut), `device`, `said` the sentence the face said when asked once more with no tools, or null, `failed`: true when none came and the pack's failure words were said) | `crates/duowave-brain/src/thinking/receipts.rs` (`unsaid`), called by `thinking/turn.rs` |
| Countdown timers (agent-first, stage 6) | `timer.set` (`who` the person or `household`; how=said; `text` the name; data `device`, `timer`, `seconds`, `name`, `kept`: true for the computer's, which the gateway keeps and rings), `timer.rung` and `timer.missed` (the computer's only; `who` duowave; how=seen; data `late_ms`), `timer.stopped` (data `by`: voice, button or cap — the cap `who` duowave, how=seen —, `rang_ms`), `timer.cancelled` (data `timers`, `by`: voice or button, `kept`); each in the course of the phrase that set the timer. A station's timers: the set, the voice stop and the cancel that our skill does; a cancel Yandex routes, Yandex's own timers and the station's ring are not seen | `crates/duowave-brain/src/skills/own/timers_skill.rs` (`set`, `tick`, `stop_these`, `cancel_these`), called by its scheduler (`TimersSkill::start`), the pill's `POST /api/v1/talk/voice/timers/stop` (`crates/duowave-ears/src/channel/routes.rs`) and «Сейчас»'s taps (`crates/duowave-apps/src/client/mod.rs`) |
| «Чутьё учится», the night's part (agent-first, stage 7) | `sense.lesson` (`who` duowave; how=guessed; `text` an example's phrase; data `night`, `id`, `what`: example or threshold, an example's `part`: sense or window, `right`: self, new, work or take, `why`: undone, moved, gave_away, asked_agent or again, a threshold's `key`: `agent`, `small:<lang>` or `seat:<lang>`, `step`, `from`, `to`, `wrong`, `missed`, `decisions`, and `state`: proposed, or applied with «Применять самой»), `sense.lesson.review` (`who` the person, how=said, or duowave, how=seen; data `id` (none for all), `what`, `review`: accepted, rejected, removed, rolled_back, reset or dropped (an example past the limits), `night`). What it reads: `sense`, `pick`, `pick.moved`, `route`, `work.state`, `work.end`, `window.dropped`, `phrase`; its page also counts `window.taken`, `receipt.missing`, `offer.open`, `offer.answered` | `crates/duowave-brain/src/sleep/sense_lessons.rs` (`learn`, `review`, `reset`, `roll_back`), called by the sleep and by «Настройки → Чутьё» (`crates/duowave-brain/src/sleep/controller.rs`) |
| Handoff | `handoff` (`to_work`, `to_system`, `way`: resume or brief, `bytes`); the brief is read from the log. Older rows of a build passed to another builder have `way` bench (retired with «Кто строит», agent-first stage 5) | `crates/duowave-brain/src/talk/handoff.rs` |
| Work systems | `step.says` from a system's line (a repeat of the work's last line is skipped), `step.limit` from its limit | `crates/duowave-brain/src/talk/systems.rs` (`heard`) |
| Bus | `bus.call` (who to whom, outcome, never the letter; `ref` to `bus_journal`); apps' calls of the home's MCP connections (`mcp/<id>`) too | `crates/duowave-rights/src/rights/journal.rs`; the provider `crates/duowave-apps/src/bus/providers/mcp.rs` |
| Runs of our runner and the systems | `step.*` from each `Step` (names, paths, commands, `ok`; never outputs or diffs; `ref` to `steps:<work>/<n>#<seq>`) | `crates/duowave-pc/src/works/events.rs`, `runner.rs` |
| A Турбо's works in folders, led from the hub (self-host stage 2, 2.2) | `step.*` of the runs there, written by the hub as its own work's: `work` and course the hub's, `folder` `<folder>@<entry>`, `ref` `steps:<work>@<entry>/<n>#<seq>`; the Турбо keeps them in the work's numbered log for the hub and writes none itself | `crates/duowave-home/src/helpers/remote_works.rs` (`RemoteWorks::step`); the log `crates/duowave-pc/src/works/hub.rs` |
| Claude Code by hand | `step.*` from its hooks (PreToolUse, PostToolUse, PostToolUseFailure), `work.answer`, `step.end` | `crates/duowave-pc/src/works/plugs/claude/course.rs` |
| Command plug | `step.says` from its status lines | `crates/duowave-pc/src/works/plugs/command.rs` |
| Watch rules | `rule` (the rule, its action: mark, ask, stop) | `crates/duowave-pc/src/works/watch/` |
| Export | `export.failed` (at most once in 10 minutes) | `crates/duowave-pc/src/works/export.rs` |
| Workshop's check | `kit.missing` (each part a draft's card names and the kit lacks, once a draft; `who` duowave; data `part`, `app` (the title), `draft` (the id), `card`) | `crates/duowave-apps/src/plugins/workshop/mod.rs` (`Workshop::check`) |
| A card's format 2 and a server's card | `kit.missing` (each part an agent's, Thinking's or a tool's server's card names and the kit lacks; `who` duowave; data `part`, `from`: `agent:<line>`, `thinking`, `server:<title>`; `work` for an agent's task) | `crates/duowave-apps/src/mcp/agent_cards.rs` (`note_missing`), called from `home_line.rs`, `thinking_card.rs`, `mcp_service.rs` |
| Workshop's check: the looks worn | `look.made` (the look each card of a draft wore on the example, written when it changes; `who` duowave; data `draft`, `app` (the title), `card`, `look`: the card's `look`, null in the theme; `work` when a work builds it); the builder's «home» reads each draft's last look: the neighbours' and the home's latest looks | `crates/duowave-apps/src/plugins/workshop/mod.rs` (`Workshop::note_looks`), `workshop/home.rs` (`looks_made`) |
| «Примерка»'s two looks | `look.picked` (`who` the person; data `app` (the title), `draft` (the id), `pick`: plain or dressy, `use`: work when the draft was made in a project's chat, else home); the builder's line of the home's taste reads each draft's last pick | `crates/duowave-apps/src/plugins/workshop/mod.rs` (`Workshop::pick_look`, route `look` in `workshop/routes.rs`), `workshop/home.rs` (`taste`) |
| Catalog | `catalog.refused` (`who` duowave; data `feed`, `file`, `why`: too_big, signature, hash, missing or format; once a feed and reason a day) | `crates/duowave-apps/src/plugins/catalog.rs` (`PackageCatalog::refused`: the feed itself, its pages' index and every page or texts file) |
| App updates | `app.update` (`who` the person or duowave; `system` the builder; `work` when a build installed it; data `app`, `from`, `to`, `by`: person, builder, catalog or bundled) | `crates/duowave-apps/src/plugins/controller.rs` (`PluginHost::note_update`), called by `workshop/mod.rs` (`install_draft`) and `catalog.rs`; `bundled.rs` (`lay_out`) writes its own when a new version is laid beside an older one; a system package's newer signed version from the catalog (`by` catalog, `who` duowave; `PackageCatalog::update_shelf`) |
| Apps switched off for a connection | `app.off_for` (`who` duowave, or the person who switched it on again; data `app`, `what` off or kept, `kind`, `by` the connection's title) | `crates/duowave-apps/src/plugins/controller.rs` (`PluginHost::switch_off_for`, `enable`), called from `gateway/src/app.rs` when an MCP server of a card's kind is ready |
| Apps' settings from the chat | `app.filled` (`who` the person; `work` when it is a work's thing; data `app`, `keys` — never the values — and `waits`) | `crates/duowave-apps/src/client/chat.rs` (`fill`) |
| The night's «Приложения» | `app.offer` (`who` duowave; data `app`, `what`: fix, look or remove, `why`, `night`) | `crates/duowave-apps/src/plugins/night.rs` |
| The desk | `desk.change` (data `desk`, `what`, `widget`; `what` `pin` or `unpin` with `agent` for an agent's card pinned or taken away) | `gateway/src/panel/desk.rs` (`write`, `reset`, `pin`, `unpin`); the diff in `crates/duowave-brain/src/talk/desks.rs` (`changes`) |
| Pinned agents' cards | `card.updated` (`who` the agent, `agent-<key id>`; how=told; data `card` (its id), `desk` (its row); never the card) | `crates/duowave-apps/src/mcp/home_line.rs` (`card_update`) |
| The home's skills | `skill.change` (`who` the agent or the person; how=said; data `skill`, `what`, `origin`) | `crates/duowave-apps/src/agent_skills.rs` (`on_change`), wired in `gateway/src/app.rs` |
| Connections | `connection.change` (`who` the person, or duowave for a card's update; how=said or seen; data `connection`, `what`, `card`, `version`, `source`, `way`, `agents`, `set`; never a key or a token) | `crates/duowave-apps/src/mcp/mcp_service.rs` (`note_change`) |
| Sets | `set.change` (`who` the person or duowave; how=said or seen; data `set`, `version`, `what` (installed, updated, removed, switched_on, switched_off, brought), `skills`, `source` (catalog or person; a person's also `from`, `repo`, `path`, `commit`, `notTaken`), `brought`, `button`, `gone`) | `crates/duowave-apps/src/sets/mod.rs` (`note_change`), `plugins/catalog.rs` for a catalog set |
| The home's agents | `agent.state` (`who` duowave; how=seen; data `agent`, `ready`, `why`, or `takes`) | `crates/duowave-brain/src/talk/systems.rs` (`agents_seen`), `crates/duowave-apps/src/mcp/agent_link.rs` (`set_takes`) |
| «Сам или агенту» (agent-first, stage 4) | `route` of the hand-over (`system` the taker; data `executor`, `why`: first, named or leader (the project's leader, projects-board §7), `by`: sense, face, named or background, `kind` agent; taken back: `why` handback or cancelled); `sense` with the question `agent` through «Чутьё»'s journal | `crates/duowave-brain/src/talk/handover.rs` (`give_to_agent`, `take_back`), `crates/duowave-brain/src/first.rs` |
| The small model's check | `sense.check` (`who` duowave; how=seen; data `provider`, `model`, `lang`, `right`, `total`, `sure_wrong`, `agent_wrong`, `passed`, `ms`) | `crates/duowave-brain/src/dialog/sense_models.rs` (`check_small`), written by `crates/duowave-brain/src/first.rs` (`check_and_write`) |
| The home line's shared tools | `home.call` outside a task (`who` the agent; how=seen; data `tool`, `mark`, `ok`, `why` when refused); inside a task `step.tool` and `step.denied` of the task's work | `crates/duowave-apps/src/mcp/home_line.rs` (`call_shared`) |
| Memory | `memory.change` (never the record's text) | `crates/duowave-brain/src/memory/service.rs` |
| Lessons of folders | `lesson.proposed`, `lesson.review`, `lesson.used` | `crates/duowave-brain/src/memory/lessons.rs` |
| The night's «Уроки работ» | `lesson.proposed` (reads `work.*`, `handoff`, `rule`, failed and limited steps) | `crates/duowave-brain/src/sleep/work_lessons.rs` |
| The hub's move (self-host 2.3) | `hub.moved` (the new hub at the install, outcome `installed`; the old hub as it steps down, outcome `stepped_down`), `hub.move.failed` (the old hub: aborted, refused, failed, stayed, with `why`), `hub.copies.removed` (an admin removed the copies moves left on a device: count, bytes) | `crates/duowave-home/src/home/hub_move.rs`, `crates/duowave-home/src/home/hub_install.rs` |
| The relay and the panel from outside (self-host stage 3, 2.1 and 2.5) | `outside.name` (the relay gave the home's outside name anew or removed it, or a second link of this home outlived its grace at the relay: name, entry, change, links), `access.outside` (a sign-in from outside: way, outcome, new device, source), `access.factor` (a person's codes turned on or off, recovery codes made anew, codes reset by an admin) | `crates/duowave-home/src/helpers/mod.rs`, `crates/duowave-rights/src/access/factors.rs` |
| Devices that dial the hub, through the relay or straight at home and in a private network (self-host stage 3, 2.7; phone spec 10.3) | `device.paired` (how=seen; a device paired with the key of «Подключить снаружи»: its entry, name, kind, whether it proved this home's key, the path it paired by, again when it paired anew, the person whose device it is), `device.removed` (its entry removed and its key taken back) | `crates/duowave-pc/src/helpers/dial_in.rs`, `crates/duowave-home/src/helpers/mod.rs` |
| «Управление экраном» (touch) on the Mac's screen (docs/plans/touch.md) | `touch.step` (how=seen; `work`, `text` the step's words; data `app`, `effect`, `actions`, `failed`, `ms`), `touch.server` (how=seen; data `phase`, `ms`, `why`, `paused`), `touch.instant` (how=said; `text` the command; data `app`, `failed`, `ms`), `touch.held` (how=seen; `work`, `text` the button; data `app`, `role`, `why`), `touch.added` (how=said; `who` the person or `household`; `work`, `text` the words said into the running work; data `lang`, `thinking_cut`; docs/plans/continuous-talk.md, А3) | `crates/duowave-pc/src/touch/work.rs`, `crates/duowave-pc/src/touch/server.rs` |
| A part's session on the computer's voice (docs/plans/continuous-talk.md, А1), and a phone's talk (docs/plans/phone-ear.md, stage 2) | `talk.session` (how=seen; `who` duowave; data `part` (`talk` for a phone's own session), `phase`: began or ended, `why`: button or command at the start; quiet, closing, busy, button, key, stop, microphone, silent or moved at the end, `ms` at the end, `device` for a phone) | `crates/duowave-ears/src/channel/mod.rs` (`start_session`, `session_over`), written through the channel's `Deps::course` (`gateway/src/computer/voice.rs`, `gateway/src/computer/phone_talk.rs`) |
| A person's talk moved between devices (docs/plans/phone-ear.md, decision 1) | `talk.moved` (how=seen; `who` the person; data `from`, `to`: computer or a phone's `turbo:<entry>`) | `crates/duowave-ears/src/channel/phone.rs` (`PhoneTalks::open`, `took_on_computer`) |
| The writer itself | `log.dropped` | `crates/duowave-base/src/course/mod.rs` |

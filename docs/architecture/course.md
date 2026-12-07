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
`?folder=<id>&limit=` finds one. Both answer `{course, events, works, next}`: events by time, the works the course went
through in the order they began, and `next` for the following page (2000 events a page). The journal's right is needed;
the admin (or whoever may change the settings) reads any course, a person the courses their own phrases began.

## Who writes what

The register. A part that starts writing events adds its line here; a new kind goes to `course/kinds.rs` with its line
first.

| Part | Kinds | Where in code |
|---|---|---|
| Requests | `phrase` (`who` the person or `household`, at the request's start), `answer`, `request.end` (`ref` to `requests`) | `crates/duowave-ears/src/requests/service.rs` |
| Router | `model` (seat, provider, model, place, tokens, ms, outcome; `ref` to `model_deals`) | `crates/duowave-brain/src/router/deals.rs` |
| «Чутьё» | `sense` (`how` = `guessed`; data `question`: route, speak, shape or command, `pick`, `p`, `by`, `ms`, `acted`, `about`, `detail` (cut to 1 KB: `shape`'s recipe, missing parts, set and data, `command`'s name); `ref` to `sense_journal`) | `crates/duowave-sense/src/sense/journal.rs` |
| «Распределитель» | `route` (`guessed` unless the executor was named) | `crates/duowave-brain/src/inbox/worker.rs` |
| Who builds | `route` for a build (`seen`: the choice is a rule's; `system` the builder, `text` its title; data `executor`, `why`: named, project, setting or auto, `waits`, `big`, `kind`: build), at each choice and hand-over | `crates/duowave-brain/src/talk/builds.rs` |
| Inbox | `inbox.in`, `inbox.taken` | `crates/duowave-brain/src/inbox/mod.rs` |
| Outbox | `outbox.sent`, `outbox.held` | `crates/duowave-brain/src/outbox/mod.rs` |
| Works | `work.start`, `work.state`, `work.question`, `work.answer`, `work.end` | `crates/duowave-brain/src/talk/layer.rs` (`course_event`) |
| Handoff | `handoff` (`to_work`, `to_system`, `way`: resume or brief, `bytes`); the brief is read from the log. A build passed to another builder: the same work, `way` bench, `from_system`, `bytes` 0 | `crates/duowave-brain/src/talk/handoff.rs`, `crates/duowave-brain/src/talk/builds.rs` (`hand_build`) |
| Work systems | `step.says` from a system's line (a repeat of the work's last line is skipped), `step.limit` from its limit | `crates/duowave-brain/src/talk/systems.rs` (`heard`) |
| Bus | `bus.call` (who to whom, outcome, never the letter; `ref` to `bus_journal`); apps' calls of the home's MCP connections (`mcp/<id>`) too | `crates/duowave-rights/src/rights/journal.rs`; the provider `crates/duowave-apps/src/bus/providers/mcp.rs` |
| Runs of our runner and the systems | `step.*` from each `Step` (names, paths, commands, `ok`; never outputs or diffs; `ref` to `steps:<work>/<n>#<seq>`) | `crates/duowave-pc/src/works/events.rs`, `runner.rs` |
| Claude Code by hand | `step.*` from its hooks (PreToolUse, PostToolUse, PostToolUseFailure), `work.answer`, `step.end` | `crates/duowave-pc/src/works/plugs/claude/course.rs` |
| Command plug | `step.says` from its status lines | `crates/duowave-pc/src/works/plugs/command.rs` |
| Watch rules | `rule` (the rule, its action: mark, ask, stop) | `crates/duowave-pc/src/works/watch/` |
| Export | `export.failed` (at most once in 10 minutes) | `crates/duowave-pc/src/works/export.rs` |
| Workshop's check | `kit.missing` (each part a draft's card names and the kit lacks, once a draft; `who` duowave; data `part`, `app` (the title), `draft` (the id), `card`) | `crates/duowave-apps/src/plugins/workshop/mod.rs` (`Workshop::check`) |
| «Примерка»'s two looks | `look.picked` (`who` the person; data `app` (the title), `draft` (the id), `pick`: plain or dressy, `use`: work when the draft was made in a project's chat, else home); the builder's line of the home's taste reads each draft's last pick | `crates/duowave-apps/src/plugins/workshop/mod.rs` (`Workshop::pick_look`, route `look` in `workshop/routes.rs`), `workshop/home.rs` (`taste`) |
| App updates | `app.update` (`who` the person or duowave; `system` the builder; `work` when a build installed it; data `app`, `from`, `to`, `by`: person, builder, catalog or bundled) | `crates/duowave-apps/src/plugins/controller.rs` (`PluginHost::note_update`), called by `workshop/mod.rs` (`install_draft`) and `catalog.rs`; `bundled.rs` (`lay_out`) writes its own when a new version is laid beside an older one; a system package's newer signed version from the catalog (`by` catalog, `who` duowave; `PackageCatalog::update_shelf`) |
| The night's «Приложения» | `app.offer` (`who` duowave; data `app`, `what`: fix, look or remove, `why`, `night`) | `crates/duowave-apps/src/plugins/night.rs` |
| The desk | `desk.change` (data `desk`, `what`, `widget`; `what` `pin` or `unpin` with `agent` for an agent's card pinned or taken away) | `gateway/src/panel/desk.rs` (`write`, `reset`, `pin`, `unpin`); the diff in `crates/duowave-brain/src/talk/desks.rs` (`changes`) |
| Pinned agents' cards | `card.updated` (`who` the agent, `agent-<key id>`; how=told; data `card` (its id), `desk` (its row); never the card) | `crates/duowave-apps/src/mcp/home_line.rs` (`card_update`) |
| Memory | `memory.change` (never the record's text) | `crates/duowave-brain/src/memory/service.rs` |
| Lessons of folders | `lesson.proposed`, `lesson.review`, `lesson.used` | `crates/duowave-brain/src/memory/lessons.rs` |
| The night's «Уроки работ» | `lesson.proposed` (reads `work.*`, `handoff`, `rule`, failed and limited steps) | `crates/duowave-brain/src/sleep/work_lessons.rs` |
| The writer itself | `log.dropped` | `crates/duowave-base/src/course/mod.rs` |

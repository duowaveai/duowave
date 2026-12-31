---
name: duowave-works
description: DuoWave works, projects and chats for agents
---

# Works, projects and talk

A work is a task an agent of the home does, shown on the page “Tasks” («Задачи») with its
steps, question and result.

- `works_list {"going"?}`: the latest works first, each with its id, state, system and result.
- `work_status {"work", "wait"?}`: one work in full: its brief, last steps, result and question. With `wait` (seconds,
  300 at most) the answer comes the moment the work ends or asks something.
- `work_start {"task", "title"?, "folder"?, "system"?}`: start a work. In a work folder (a code project: Claude Code,
  Codex or bb takes it), or with none. The folder's or the home's agent takes it unless you name one. Never give a work
  to yourself: do it. `title` is the name the person sees on its card, a few words in their language: what is made, not
  an order («Страница контактов»). Without it the card shows the first words of the task.
- `work_tell {"work", "text"}`: add to a work going on; its agent takes it in between its steps.
- `work_stop {"work"}`: stop it.

A work you started goes on by itself, and DuoWave tells the person when it ends: say what you started and finish your
turn. Wait only when your own task needs what the work makes: `work_status {"work": "49", "wait": 240}`, and again while
it still goes. Never `sleep` for it: the end comes to that call at once, and a sleep only learns of it late.

## The plan of your task

A task of three steps or more gets a plan the person sees on the board «Проекты»: «Идёт · 2 из 4», each step with its
tick. Send it with `task_plan`, whole each time:
- first, before the first step;
- again when a step ends, or a new step appears.

```json
{"task": "dw-42", "sub": "14–18 мая · двое", "entries": [
  {"text": "Найти прямые рейсы на утро", "state": "done"},
  {"text": "Тихий отель у моря", "state": "working"},
  {"text": "Столик на первый вечер", "state": "pending"},
  {"text": "Забронировать и оплатить", "state": "pending"}
]}
```

- States: `pending`, `working`, `done`, `skipped`. One step is `working` at a time.
- A step is a few words in the person's language, at most 120 characters; at most 12 steps. `sub` is an optional
  line under the task's title, at most 80 characters.
- Keep the words of the steps from call to call: a step with the same words stays done. Change the plan only when the
  task changed.
- A step that waits for the person's yes is not yours to tick: ask with a sheet (`ask_yes_no`, or the `sheet` of an
  outward tool), and DuoWave ticks it after the yes.
- When your task goes on from an earlier one, its note carries the plan so far: go on from the first step that is not
  done.

## A timer set in a task

A timer you set while doing a task (`follow_up`, `watch`, `every`) belongs to it: name it with `work` (`dw-42`), or
leave it out when that task is your only one going. Its runs then go on in the task's project, the task's card shows
the timer's title as its switch, and the task stays on the board while the timer is on. A regular task (`every`)
keeps its plan from run to run: each run begins it again, with the same steps.

```json
{"what": "Цена билета Москва — Лиссабон, сказать, если дешевле 300 €", "every": "6h", "work": "dw-42",
 "title": "Сказать, если цена упадёт"}
```

Projects hold a chat and a folder:
- `projects_list`: the home's shared chat (`main`) and its projects.
- `thread_read {"thread"?, "limit"?}`: the last lines of a chat, oldest first.
- `project_create {"title"}`: a new project.

You read and make what the household sees, never a person's own chats.

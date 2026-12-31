---
name: duowave-home
description: How to work with a DuoWave home and its tools
---

# Working with a DuoWave home

DuoWave is the voice hub of this home. Its MCP server (`duowave`, at `/mcp/home`) is your one way into the home.
You see only the tools your key was given; a tool you lack answers why in words.

Start a task with `home_brief`: the short passport of the home (what goes on now, the person's wishes, the agents, the
devices and screens, the apps, the connections). Ask it for one part in full when you need it, as
`home_brief {"part": "apps"}`. Every task note already ends with the passport.

## The groups of tools

| Group | Tools | Skill |
|---|---|---|
| The home | `home_brief`, `player_control` | this one |
| Apps | `apps_list`, `app_call` | this one |
| Desks and widgets | `desks_list`, `widget_place`, `widget_move`, `widget_remove`, `desk_show`, `show_card` | `duowave-desks` |
| Screens and windows | `open_place`, `open_project`, the devices' tools | `duowave-screens` |
| Works | `works_list`, `work_status`, `work_start`, `work_tell`, `work_stop` | `duowave-works` |
| Projects and talk | `projects_list`, `thread_read`, `project_create` | `duowave-works` |
| Search | `find`, `open_found` | this one |
| Memory | `recall`, `remember`, `forget`, `wishes` | `duowave-memory` |
| Voice and time | `say`, `notify`, `ask_yes_no`, `ask_choice`, the timers | this one |
| Skills | `skills_list`, `skill_open`, `skill_save`, `skill_remove` | this one |

## Marks

Each tool is `read`, `change` or `outward`:
- `read` only looks.
- `change` acts and can be undone: a widget placed, a window opened, a work started.
- `outward` sends something outside the home, spends money or writes what other people share. DuoWave asks the
  person «Разрешить?» first, by a tap. A refusal comes back as `not called: the person did not allow it`: do not try
  again in other words, tell the person what you wanted to do.

## Apps

`apps_list` gives the apps that are on, each with its tools, their marks and their input. `app_call` runs one with
your own rights: `{"tool": "weather_now", "input": {"city": "Lisbon"}}`. An app's keys never reach you.

## What plays

`home_brief {"part": "devices"}` names the speakers and the computer, what plays on each and how loud. `player_control`
stops it, pauses it, goes on with it or changes the volume: `{"action": "stop"}`. Name a `device` only when the person
named one. Without it the device that plays is taken, and the answer says which. If several could be meant, nothing is
done and the answer names them: ask the person. To start a station or a song, call the app's own tool with `app_call`,
with `room` for the device.

## Tasks

Name the task you work on in a call with `task` (`dw-…` from the task line) when a tool takes it: the step goes into
the work's history. Begin your final answer with the result in one or two short sentences: DuoWave says them aloud.

## Skills

`skills_list` names the skills of the home, `skill_open` reads one. When you learn how to do something in this home
that will hold next time, save it with `skill_save`: a short `SKILL.md` body and its description (60 characters at
most, as it is listed). You may change or remove only skills agents wrote.

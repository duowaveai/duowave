# Summary templates

The six built-in templates of the call notes; `src/summaries.rs` builds them in. Each is structure only: ids, the
headings and the instructions for the language model, in English. The model writes the notes, the headings included,
in the meeting's language; a program names a template in its own words, by its `id`.

Adapted from Meetily (https://github.com/Zackriya-Solutions/meetily), `frontend/src-tauri/templates/*.json`.
MIT License, Copyright (c) 2024 Zackriya Solutions; the license text is in `THIRD_PARTY.md` at the repository's root.

| File | Meetily's file |
| --- | --- |
| `standard_meeting.json` | `standard_meeting.json` |
| `daily_standup.json` | `daily_standup.json` |
| `project_sync.json` | `project_sync.json` |
| `retrospective.json` | `retrospective.json` |
| `client_call.json` | `sales_marketing_client_call.json` |
| `psychiatric_session.json` | `psychatric_session.json` |

What changed from Meetily's:

- `name` and `description`, words a person reads, are gone: the program words a template by its `id`. A short
  `purpose` tells the model what kind of meeting it is.
- Each section has an `id`; its `title` is now `heading`, which the model writes in the meeting's language.
- `format`: Meetily's `string` is `line`; a `list` with an `item_format` or `example_item_format` (a Markdown table
  header) is a `table` with its `columns`, in plain words.
- Instructions were reworded where a model cannot follow them from a transcript alone: the psychiatric note's audit
  trail asks for a blank for the clinician's review instead of a reviewer and an AI version.

## Fields

- `id`: the template's id, as its file is named: lower case letters, digits and `_`.
- `purpose`: for the model, not for people.
- `sections`, in order, each with:
  - `id`: unique in the template;
  - `heading`: the heading, in English, for the model to write in the meeting's language;
  - `instruction`: what the model writes under it;
  - `format`: `paragraph`, `list`, `table` or `line`;
  - `columns`: a table's columns, in English, for the model to write in the meeting's language.

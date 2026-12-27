---
name: duowave-show
description: Pictures, films, sound and files shown in the chat
metadata:
  answer: media
  when: the result is a thing to see or hear that is there already or that a tool just made, such as a render, a photo, a screenshot, a film, a recording or a document they asked for
  quick: when it is better seen or heard than told
---

# A picture, a film, a sound or a file in the chat

The person sees nothing of what your tools give you: a picture that came to you stays with you until you show it. Shown,
it stands in the chat, large, and opens at a touch. DuoWave keeps it in «Результаты».

**A card or a thing shown.** Things only to see or hear are shown by themselves. Several things with words, numbers or a
choice are a card, their pictures in it (`duowave-cards`).

**Not this:** what you would write yourself to be read (a page, `duowave-pages`), rows to sort (`duowave-tables`), a paper
to print (`duowave-pdf`). A picture that only decorates an answer is not shown at all.

## How to show it

`show_card` for this task, before your final answer:

```json
{"task": "dw-1a2b3c4d", "say": "Сцена готова.", "file": {"path": "g-1a2b3c4d5e6f", "title": "Сцена в Blender"}}
```

What `file` may name:

- **A thing a tool of DuoWave's connections gave you.** Its answer names it: `[picture g-1a2b3c4d5e6f, 1280×720, …]`. Give
  the name `g-…` as `path`, as it is written. It is there for a day.
- **A file you made,** by its path in `/opt/data/DuoWave/` (the built-in agent only).
- **A file on the web,** by its `https://` address as `url`: a picture, a PDF, a table or a document. A page of the web is
  a link, not a file.

Several pictures of things to choose from are the `picture` of a card's items (`duowave-cards`); an item's `picture` takes
a `g-…` too.

## What to show

- **The last good one,** not every try. Three renders on the way to one are one picture, unless the person compares them.
- **What was asked for, whole:** the film and not a frame of it, the document and not a photo of its first page.
- **Look at it first,** when you can: an empty render, a black screenshot or an error page is not a result. Say what went
  wrong instead.
- **Somebody else's face, papers or messages** are shown only when the person asked for that very thing.

Then one or two sentences: what it is and what matters in it. Do not describe what the person sees for themself. Never say
«показал» or «прикрепил» ("shown", "attached") when `show_card` did not answer `shown`.

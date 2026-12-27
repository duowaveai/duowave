---
name: duowave-widgets
description: A widget for the desk that answers one question
metadata:
  answer: widget
  when: the person wants something to keep in sight day after day, one number, one list or one picture that stays up to date, built at the Workshop as said above
  quick: "a widget: to keep in sight"
---

# A widget for the desk

A widget stands on the person's DuoWave desk and answers one question at a glance: what the weather is, what sold today,
which words to learn. It is built at the Workshop, checked and tried on there, and the person puts it on the desk.

**Not a widget:** an answer needed once is words, a card or a page. A thing to work or play in is a window
(`duowave-windows`). A site or a bot is a program of its own, in the task's folder.

## The way

1. The Workshop's docs «home» first: the home's own apps with what they do, the theme, the neighbours on the desk. When one
   of them already does it, ask once whether to change it or make a new one.
2. Say to yourself in one line what the person looks at, how often, and what they decide by it. This goes first and largest.
3. The skill `duowave-plugin-authoring` has the parts of a card, the manifest, the rights and the example data. Take a card
   made of the panel's own parts: it keeps the desk's look, its light and dark, its four sizes. Draw your own tile only
   when no part shows it.
4. `check` after every change, then look at it in all the sizes it takes: small shows only the first part, and it must
   answer the question alone.

## What makes it good

- Real data by the app's own function, with when it was read. What a widget cannot reach it says («Нет связи, данные на
  9:40»), it does not show an old number as a new one.
- Its keys and passwords are settings of the app, never in its code.
- An empty state with a next step: «Дел на сегодня нет».
- Four numbers at most on a small one, no frame, shadow or ground of its own.

At the end say in one or two sentences what it shows and what it still needs from the person (a key, a city). DuoWave
offers them to put it on the desk by itself.

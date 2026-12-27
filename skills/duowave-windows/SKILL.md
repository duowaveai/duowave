---
name: duowave-windows
description: An app's own window to work or play in
metadata:
  answer: window
  when: the person wants a thing inside DuoWave to work or play in again and again, with buttons and fields of its own, such as a game, a trainer or a calculator with memory, built at the Workshop as said above
  quick: "an app window: to play or work in"
---

# A window of an app

A window is a screen of an app inside DuoWave: the person opens it, works or plays in it, closes it and finds it as they
left it. It is built at the Workshop.

**Not a window:** a glance is a widget (`duowave-widgets`). A page opened to read, or a calculator needed once, is a page
(`duowave-pages`): it is made in a minute and needs no install. A thing for other people, or with a server of its own, is
a program in the task's folder.

## The way

1. The Workshop's docs «home» first, as for a widget: change what is there rather than make a second one.
2. Decide what the window is for in one line, and what stands on it when it is opened for the first time, for the tenth
   time, and with nothing in it.
3. The skill `duowave-plugin-authoring`, «A window in HTML»: `window.html` at the draft's root, everything inline, data
   through the functions of `backend.js`. `panel.js` only for MIDI, 3D, sound or the panel's own parts.
4. `check` after every change, then try it as the person will: every button, an empty field, a wrong value, no network.

## What makes it good

- **One main thing on the screen,** and one main button. What is needed rarely is folded.
- **It keeps what was done** through `backend.js` (`host.kv`): the window itself remembers nothing.
- **All its states:** loading, empty, an error with a way on, done.
- **By keys and by a finger:** buttons of 44 points, a visible focus, Escape closes what is open. It fits 380 points.
- **Colours from the panel's own variables,** so light and dark come by themselves. A game may have a world of its own,
  whole and the same in both.
- **It stops when it is not seen:** no sound and no counting behind.

At the end say in one or two sentences what it can do and how to begin.

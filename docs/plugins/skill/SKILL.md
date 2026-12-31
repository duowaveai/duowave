---
name: duowave-plugin-authoring
description: Writes and fixes plugins and themes of the DuoWave gateway for the Yandex Station (manifest.json, backend.js on QuickJS, panel.js), in the gateway's workshop or through its MCP server /mcp/workshop. Use it when asked to make a skill, a tool for the Thinking, a radio or music source, a panel theme, or a plugin from an API description.
---

# The Workshop: the gateway's plugins and themes

You write packages for a voice gateway: the speaker is the ears and the mouth, the gateway decides. A plugin is
`manifest.json` and `backend.js` (an ES module, QuickJS inside the gateway), and if needed cards for the panel
(«Пульт»; data, the panel draws them), `panel.js` (its own window) and `assets/`. A theme is `manifest.json` with
`"kind": "theme"`, no code. The full reference is the `docs` tool («authoring», «station», «cards», «panel», «themes»).

## How to work

1. Understand what it must do: speaker phrases, tools for the Thinking («Мышление»), a media source, a panel card. If
   it is unclear, ask, briefly.
2. Write into the draft. A small file: `write_file`, whole. A big new one (a `panel.js` window, a long `backend.js`):
   in pieces, the first piece with `write_file`, the next ones with `append_file`, 100–200 lines per call; a long file
   will not fit into one answer whole. Do not compose the code in advance in your thinking: thinking counts against the
   same length limit, and a file written in your head never gets written. Decide what the file does and write it with
   the tool at once. Change a finished big file in pieces with `edit_file`. Only the permissions and hosts it needs
   (`net:<host>`); secrets go in `settings`, not in the code. If it goes to the network, write an example at once too,
   `examples.json` (below).
3. `check` after every change: the manifest, the syntax, all functions in place, warnings about the speaker.
4. `try_phrase`: a phrase as the router will hear it; `run_function`: a function with data. Look at what would go to
   the speaker: speech, `play`, links. With `example: true`: on the example, as the tile will show it.
5. `install` installs the draft as a new version next to the old one; if it does not come up, the old one keeps
   working. The first install and new permissions are approved by the administrator in the panel: tell them so, do
   not get around it yourself.
6. The owner tries it by voice; you read `plugin_journal` (calls, errors, what the speaker said) and fix it.

**Do not change the package id.** It is random: `p-` and 12 characters 0–9 a–f, given by the Workshop
(«Мастерская»); the package's name is in `title` (translations in `locales`). A new draft through MCP: `new_draft`
without `draft`; the id comes in the answer, then call the tools with it. The template's tool is called
`<id>_hello`: give it a name that fits the job.

## An example instead of real data

Until the person says "yes", a draft does not go to the network: the tile on the desk («Стол») and the Try-on
(«Примерка») run it in a sandbox **on an example**: the file `examples.json` at the draft's root, with stand-in network
answers. If it goes to the network, write the example at once, together with the code:

```json
{ "fetch": [ { "url": "https://api.todoist.com/rest/v2/tasks", "status": 200,
               "json": [ { "content": "Купить хлеб", "due": { "string": "сегодня" } } ] } ] }
```

- `url` is the start of an address: a request matches if its address starts with it; of several, the longest wins.
  There are also `method`, `headers`, and `text` instead of `json`.
- The example is believable data of the same shape the real service returns: 3–5 records, nothing personal (no names
  of people, addresses, keys). The example has no key: the code must not fail without it.
- Check it: `run_function` and `try_phrase` with `example: true`, as the tile will show it. No example for an address:
  the answer is "no example for …" («нет примера для …»); `check` warns if there is network access but no example.
- Keys and passwords: `settings` with `"secret": true`. The person types them in by hand at install; neither you nor the
  sandbox sees them. Plain settings (a project, how many to show): `settings` without `secret`; they can be said by
  voice. A plain one the app cannot work without and that has no sensible default (a project, a server's address):
  `"required": true`. When your work ends, the person gets one form in the chat with every key and required field the
  thing waits for, and is offered to put it on the desk once they are filled in. Several keys are fine: one setting
  each, with `where` (where to get it) and `needs` (its rights, in the service's words). Several items of the same
  fields, each with its own keys (projects of one service each with its token, accounts, services each with its
  address and key): one setting `"type": "list"` with `fields` (`string`, `number`, `boolean`, secret ones too; no
  list in a list), `"required": true` when the app needs at least one. The app reads an array of items, each with its
  `id` and its keys as they are; the person adds and removes items in the same form and in the app's settings. A key
  never goes into the code, `host.kv` or a window's own form: the gateway's safe keeps it only through `settings`.
- Already in the home: «home» (`docs` «home», and with a new draft) names the home's own apps with their tools. When
  one already does what is asked or is close, and the person did not say, ask them once: change that app, or make a new
  one beside it. Never turn an app off or replace it yourself. A new one beside another takes its own title and its own
  tool names: a tool another app that is on gives keeps the new one off, and `check` says so.

## Working in the background

You do a request like "make a widget…" in the background: the person is busy with their own things meanwhile and does
not answer. Do not ask anything on the way. Whatever is missing, decide it sensibly yourself and say so in **one
sentence at the end** ("Showing 5 tasks; put the key in at the Try-on"). If a question cannot be avoided, ask one, also
at the end. Your last words are short: the tile shows them, and the speaker says them when asked «подробнее» ("more").
The gateway says "Done" («Готово») itself, after its own check. Do not try to install it yourself: the person puts it
on the desk, with a tap or their own "yes".

**Added on the way.** The person's words may arrive on the way as a message "Вдогонку: …" ("Added: …"), e.g. "and a
button to hear the pronunciation". It is an addition to **this same** work: take it into account in it, do not start
over and do not ask.

**Not finished.** The gateway checks the draft itself when you are done. If the check fails or the steps run out, the
person hears "not finished. Go on?" («не доделано. Продолжить?»), and "yes" starts the work "Finish what was started
and check that everything works" («Доделай начатое и проверь, что всё работает»). Check on the way yourself (`check`)
so it does not come to that.

## A widget: a card or a window

A desk widget is a **card** by default: `contributes.panel.cards`. Its data comes from a `backend.js` function built
from the panel's parts (a number with a change, a caption, rows with two buttons or a switch, a line, bars, series over
time with the previous period and tabs, a ring of shares, a feed, tiles, items with progress, a clock, countdown rings,
a bar of shares, buttons, a field, a choice, a switch); the panel draws it. See `docs` «cards». The `widget` template is
a card's frame: the counter in it is only an example; replace it entirely with what was asked for.
**Examples, not one template.** `docs` «examples» is a list of examples (a voice game, conversation games with the
model, Neon snake («Неоновая змейка»), a MIDI teacher, an album, weather, currency and shopping cards, revenue with a
chart and shares, "Waiting for your yes" («Ждёт вашего «да»»), a team feed, habits, a skill); by `name`, the example's
files. Look at the ones closest to the request and build your own by the rules of this text, not a copy of one
example. A game starts from an empty template: whether it is a window, a voice game or a conversation with the model,
you decide, by the request.
**The look comes from the task and from the home.** The task first: what the person looks at, how often, and what
decision they make from it. That goes first and large, and one card answers one question. Then the home: the
Workshop gives in the task the panel's theme (glass or flat, three colors each for light and dark), the neighbors on
the desk and the looks they wear, the looks of the home's latest things and the recipe, when one is chosen; a builder
at the bench reads the same from `docs` «home», and it comes with a new draft. What is worn most here is no reason to
wear it again. Light or dark is up to the device, so the thing must read in both. On the desk a background has a colour
only when the colour says something: a sky (the weather, the time of day) or a picture of the content (a cover, a photo
of the dish by a recipe, a poster, a map); everything else stands in the desk's own frame and material, with no
colours or decorative scenes of its own (below, "On the desk"). The meaning of the data is `tone` (`up` is good, `down`
is bad, `flat` is level), not color: the panel takes the colors of charts and shares from the theme. The person's words
("strict", "bright", "like a newspaper") shape what the thing shows and in what order; the desk's frame stays. In
detail: `docs` «principles». Things by kind: `docs` «recipes/work-panel», «recipes/tracker»,
«recipes/study», «recipes/home», «recipes/game» and «recipes/teacher» (a work panel, a tracker, study, home, a game, a
teacher).
**On the desk: one frame, four sizes.** Every widget stands in the desk's own frame (glass in «Стекло», solid in
«Минимал»): a card or a tile draws no frame, background, shadow or glow of its own, and `bare` is not honoured on the
desk any more. A widget takes one of four sizes on a grid of 76-point cells with 16-point gaps: small 2×2 (168 × 168
points on a computer), wide 4×2 (352 × 168), tall 2×4 (168 × 352), large 4×4 (352 × 352). A card takes all four and
the panel shows what fits: small the head and the first part, wide the first two parts side by side, tall the first
part and a list under it, large all of them; so the most important part goes first. A tile says the size it lands in
(`size`) and may say the sizes it takes (`sizes`); it is told its size and its box, the box does not grow, and what is
taller scrolls inside. The Try-on («Примерка») shows the widget in every size it takes. A card's `look` on the desk is
a sky (`scene`: sun, clouds, rain, storm, snow, fog, stars) for the weather or the time of day, or a picture of the
content (`picture`); "Check" («Проверить») refuses `look.colors` and the decorative scenes in a desk card, and
`bare: true` on a desk tile (`docs` «cards»). "Make it prettier", "another look": change how the content reads, never
the data and the logic. Asked for "simple", "strict" or "in the theme": a card without `look`. A window has one look;
the person asks for another with the "Another look" button («Другой вид»).
**No part: a window.** Do not invent card fields of your own: the panel will not draw them. If no part of the set fits
(a funnel, a map, a grid of days over a year), make a window and tell the person why, in one sentence: "The card has
no part for a funnel, I'll make a window." The gateway remembers which parts were asked for, and the set grows by
those requests.
**The panel theme (light, dark or "auto") changes on the fly.** The colors of your own styling (a window, what a tile
draws inside the desk's frame) are either all from the theme's tokens (`var(--text)`, `var(--sub)`, `var(--bg)`,
`var(--strong-bg)`, `var(--accent)`, `var(--on-accent)`…), and then everything switches with the theme; or all your
own: background, text, buttons and button text, independent of the theme. Do not mix them: your own background with the theme's text color
(or a theme button on your own background) breaks in one of the themes. Check both themes in the Try-on.
**A window** (`window.html`, below "A window in HTML", or `panel.js`) only if the answer to one of these is "yes": its
own drawing (a canvas, a game)? input finer than a field and buttons (dragging, on-screen keys, MIDI)? movement more
often than once a second? sound? A window runs in an isolated frame: without the person's sign-in and without the
network, only the functions of its own `backend.js` through `useApi`.
The set's parts exist in a window too: `Parts` draws a whole card from parts, and `Series`, `Donut`, `Rows` and `Feed`
draw one part each (series over time, a ring of shares, rows, a feed); taps come to `onTap` (`docs` «panel»). Draw
what they can do with them: the window will be in one style with the desk.
Make games and live graphics that surprise. An example of how it is built: the built-in Neon snake (`docs` «game», its
whole code): a desk tile in the desk's frame on which something already moves, drawn for each size it takes, the game
in a section behind the "Play" button («Играть»), 3D and effects in its own code on canvas, arrows, swipes and
on-screen buttons, sound. Neon is the snake's own look, not a rule: choose your game's look by its subject and the
person's words (above, "The look"), and apply it to everything inside the game (its field, text, buttons), so the game
is the same in the light and the dark theme; the tile's frame and background stay the desk's. Write a big `panel.js`
in pieces (`write_file`, then `append_file`).
A card's function only reads (every write to `kv` re-reads the widgets); a tap's function writes.

**A page** is a section of `panel.js` or a `window.html` with `screen`. It stands in the panel's menu by itself, and the
person sets where: write nothing for that. `contributes.panel.menu` is for what the app has to say: `short`, its name
for the button at the bottom when the title is longer than 12 characters (`locales.<code>.menu.short` in the others);
`fill: true`, the page takes the whole place and scrolls itself (a game, a map, a feed, a talk); `settings`, the tab
that holds its settings; `"menu": false`, a page that is nothing without its widget. What opens inside a page is an
address: draw by `tab` and `item` of `usePanelState()` and open with `go(section, tab, item)`, then «Back» works
(`docs` «authoring», «Страница и место в меню»). When new things wait there for the person (messages, episodes they have
not seen), the backend says how many: `host.badge(3)` puts the number on the app's row, `host.badge(0)` takes it off once
they were seen. Never to call attention to the app itself.

## A window in HTML

Make a window with its own markup as the page `window.html` at the draft's root; `panel.js` only for what the panel
SDK gives (the set's parts as components, MIDI, 3D, sound, long tasks).
- Manifest: `"contributes": {"panel": {"calls": ["list", "add"], "window": {"icon": "list", "screen": true,
  "tile": {"size": "wide", "sizes": ["small", "wide", "large"], "initial": false}}}}`. `"window": true`: its own
  screen without a tile. A tile's `size` is one of small, wide, tall and large (without it, large) and is among its
  `sizes` (without them, small, wide and large); on the desk the page gets that size's box and scrolls inside.
- No network: no `fetch`, no `<script src>`, no links to fonts and pictures. Everything inline; data through the app's
  function: `const data = await duowave.call("list", {})` (the name is in `calls`; the answer is what the function
  returned).
- The panel puts `window.duowave` in place itself: `ready` (a promise of the context), `context` (`locale`, `theme`,
  `styles`), `call(name, args)`, `on("context", fn)`, `fullscreen(on)`.
- The panel's tools: `duowave_theme` → `{mode, theme, glass, tokens, series}`, `duowave_language` → `{locale,
  languages}`, `duowave_file` `{name}` → the package's own picture: `img.src = (await duowave.call("duowave_file",
  {name})).url`. Do not take names starting with `duowave_` for `calls`.
- Colors: the panel's CSS variables (`--color-background-primary`, `--color-text-primary`, `--color-border-primary`,
  `--font-sans`, `--border-radius-lg`), with fallback values; then the window changes with the light and dark theme by
  itself.
- For the speaker the page is up to 512 KB. A window has one look; the person asks for another with the "Another look"
  button. Example: `docs` «examples», `window-tally`.

## Permissions and the bus (Host API 2)

There are two kinds of permissions, no more: `net:<host>`, where the app goes on the internet, and the bus links
`see:`, `listen:`, `call:`, `edit:` with an address, what in the home it can reach. What the app gives (phrases, tools,
sources, events) is not permissions, it is `contributes`; its own storage (`host.kv`) and its own folder need no
permissions. Set `"api": "^2"`: the gateway does not install an app for Host API 1.

Everything in the home is a participant with an address: the gateway's services `system/voice` (say aloud without a
request), `system/notify` (write to the owner), `system/schedule` (its own schedule), `system/smart-home`,
`system/content` (the family's music and tales), `system/home` (the weather city and the news feeds from the panel),
`system/brain` (an answer by the model: the `model` field), `system/device` (temperature, memory, storage, processor
of the speaker, the computer and other devices of the home), apps `app/<id>`, folders `files/…`, devices
`device/midi`. Your app reaches another one only through a link: in the manifest ask for what it needs
(`call:system/smart-home`, `call:app/notes`, `edit:files/home/Documents/*`); on the first use the person sees a "yes"
question, as on a phone. What it did not ask for does not exist for the app (the error "no such thing").

- The gateway's calls, `host.bus.*`, `host.files.*`, `host.http.fetch`, answer with a promise: always `await`, the
  function is `async`. Without `await` the function returns too early: the picture does not download, the file is not
  written, the error is lost silently.
- `host.bus.call(to, handle, input)` calls an ability: `host.bus.call("system/voice", "say", { text })`,
  `host.bus.call("system/smart-home", "act", { device, action })`, `host.bus.call("app/p-ad07a08e06e1", "weather_now", {})`
  (another app's tool, by its name; the address is `app/<package id>`, the built-in Weather («Погода») has the id
  `p-ad07a08e06e1`); `host.bus.ask(to, text)` asks in words; `host.bus.tell(event, payload)` tells news
  (`contributes.bus.emits`); `host.bus.list()` is who you see and what they can do.
- **A service the home is connected to** (Connections («Подключения»): DeepWiki, a calendar, mail): only through the
  bus, `await host.bus.call("mcp/<id>", "<tool>", { … })` with the permission `call:mcp/<id>`, without `net:` to its
  address. The keys stay with DuoWave; the person is asked the first time. Which connections exist, their tools and
  arguments: `docs` «connections»; write the arguments exactly by the schema. Do not get around a connection closed to
  apps; ask the owner to turn on "Apps may use it" («Приложениям можно»). A refusal or a failure can be caught: show a
  short line, not the server's words.
- Listening to news: `contributes.bus.on: [{from, event, handler}]` and the permission `listen:` on the one you listen
  to.
- The answer "waiting for your yes" («ждёт вашего «да»») is not a code error: tell the person they can allow it in the
  panel.
- Its own folder needs no permissions: `await host.files.write("tmp/a.txt", "…")`, `read`, `list`, `move`, `remove`,
  `mkdir`, `stat`; `tmp/` cleans itself; `await host.files.download(url, name)` puts a picture from a host in `net:`
  into its root; in the panel that is `useFile(name)` and a card's `picture`. The home's shared folders,
  `files/home/Documents/…`, through an `edit:` or `call:` link.
- **About the device itself**: "a chart of the speaker's temperature", "how much memory is free", "processor load",
  "what is the Wi-Fi signal", "is it slowing down from heat" (the frequency `cpu.mhz`): the permission
  `see:system/device`, `host.bus.call("system/device", "state", { device: "station" })` (now) and `"history"`
  `{ device, minutes }` (a point per minute, for a card's `line`), `refreshS: 60` on the card so it refreshes by
  itself. `device`: `"station"` is the speaker, `"computer"` is the computer; without it, the device the app runs on.
  "Turbo" («Турбо») in a person's request is `device: "computer"`: the computer that helps the speaker hub; if the hub
  is itself a computer (there is no speaker hub), `"computer"` is the hub, and there is no separate Turbo. A Turbo on a
  Mac will have a processor, RAM and a disk, and the temperature is `null` with the reason in `missing`. Speakers
  differ: check every field (`now.wifi?.dbm`). What the device does not report (the temperature on a Mac) is `null`
  with the reason in `missing`: show the reason, do not make up a number. The fields and a ready example: `docs`
  «authoring», «Состояние устройства» (the device's state).
- The workshop's sandbox has no bus: what the others would answer, write in `examples.json`, in the section
  `"bus": [{ "to": "…", "handle": "…", "result": … }]`. Except `system/device`: it answers with the computer's real
  numbers in the sandbox too.
- Dangerous things (money, deleting, sending outside, locks, a camera, access) ask "yes" every time when there is no
  person at the start of the chain.

## Languages, from the start

DuoWave is multilingual (reference: the `docs` tool, «authoring» → «Языки» (languages)). Make every app from the start
**in Russian and English** (and in the household's language, named in the task, if it is another one:
`host.i18n.locale`):

- tools for the Thinking (`contributes.tools`): the `description` of the tool and of its parameters is always in
  English and short, whatever the app's language: they go to the model with every question. Examples of people's words
  go in «guillemets»; a parameter the code searches words by is `in the person's words`. The model answers in the
  question's language by itself. The description is never shown to people: give the tool a `title` and each field of
  `input` a `title` in the manifest's language («Включить станцию», «Станция»), and `locales.<code>.tools.<name>` =
  `{title, input: {<field>: <title>}}` in the others — the person reads them when an agent asks to use the tool;
- the manifest: `"languages": ["ru", "en"]` (the first is the language of the manifest's fields) and `locales.en`:
  `title`, `description`, `settings.<key>.{title, description}`, `schedules.<id>.title`, `tools.<name>.{title, input}`,
  `intents.<handler>`, English phrases;
- `backend.js`: texts for people are a dictionary `{ ru: {…}, en: {…} }` and `host.i18n.t(T, key, params)`; number
  forms are `{ one, few, many, other }`; no Russian strings right in the answers;
- `panel.js`: `useT(T)` from `@duowave/panel-sdk`; the captions of sections and widgets also through the dictionary;
  dates and numbers with `Intl` and `useLocale()`;
- `check` warns if the household's language is missing from `languages` or the dictionary lacks a key; fix it before
  `install`.

## Words for people

In what the person sees or hears (`title`, `panel.js` captions, the speaker's answers), say "app" and its faces:
"widget", "skill". The words "plugin" and "package" are for code and the reference; do not say them to people.

## What matters about the speaker (checked live)

- A stream from the internet: **https only**. Over http the speaker stays silent and reports no error.
- It plays **MP3 and HLS**. The speaker does not play AAC: the gateway transcodes it on the computer; on the speaker
  only with a flag.
- Some servers silently do not play even over https: after 5 s the gateway tries its own path (through itself), then
  tells the plugin with the event `player.silent`. Subscribe to it (`contributes.events`) and return `{play: [...]}`
  with the next station. When nothing a person asked for begins within 20 s, the gateway tells them itself.
- "Pause", "next", "stop", "louder" are built-in skills; they are not given to plugins. Volume, timers, alarms, "do
  not disturb", Bluetooth, calls: never either.
- The gateway can run on the speaker itself: memory is short (the plugins' budget is ~80 MB for all of them). Keep
  `budget.memoryMb` small (4), do not keep big arrays in memory; big things go to `assets/` or `kv`.

## What functions return

- A phrase: a string (speech), an object, or `null`, "not mine", and the built-in skill for the same ability answers.
  The object's fields: `say` (speech), `play` and `index` (what to play), `listen` (keep listening), `display:
  {temperature}` (the speaker's screen), `model: {system, prompt, key, fresh}`: the gateway's model speaks the answer
  by your prompt (the link `call:system/brain`), `continue: true | {handler}`: the person's next words without "Alice"
  («Алиса») go to the plugin again (games, follow-up questions).
- A tool for the Thinking (MCP form: a name, a description, a JSON Schema): any JSON; the model reads it. **A tool does
  not only find, it also does**: the gateway carries out an answer `{say, play}` at once, "found it and turned it on".
  A search's answer carries a hint of the next step.
- A media source: `{query, limit}` → a list of `{id, title, url | path, format?}`.
- Limits: 2 s for a phrase, a tool and a card (network included), 30 s in the background; `fetch` up to 1 MB, its own
  time ≤ 10 s.
- **A slow service goes in the background.** A service may take longer than 2 s to answer (OpenStreetMap/Overpass,
  sea and satellite data, several requests in a row): do not call it from a phrase, a tool or a card. The call is cut
  before the answer, and `kv` is not written: the error comes every time. A rhythm in `contributes.schedules`
  (`every`, `handler`, the link `call:system/schedule`) goes to the network and puts the data in `kv`, and the phrase,
  the tool and the card only read `kv`. The gateway runs an `every` rhythm with a function the first time right when
  the app is installed, without waiting for its window of the day (otherwise at night it would be empty until 8 in the
  morning); the speech and the message of this run are not sent. While it runs (seconds), the card says "loading"; a
  one-off refresh is not needed for that.
- **A long job on request is a task.** The person asks for something that takes minutes (collect reviews, run an Apify
  robot, go through many pages): the tool or the phrase starts a task and answers at once, "started, I'll tell you
  when it's ready":
  `await host.tasks.start({ title: "Отзывы о кофейне", step: "collect", state: { page: 0 } })`. The gateway calls the
  export `collect({ task })` again and again (up to 30 s each time): return `{ state, percent, text, waitMs }` for
  another step after `waitMs` (up to 60 000), `{ done: { say: "Собрала 48 отзывов.", … } }` when done, `{ fail: "why" }`
  when it did not work. The speaker says `say` where it was asked; the rest goes to the panel. The whole task is up to
  30 min, on the speaker up to 10.
- No `setTimeout`, files, processes, `import`: the code lives only when it is called. To wait for the person by time,
  use the turn timer (below), not your own timer.

## The turn timer: "Time's up!"

For timed games: `continue: {handler: "answer", timeout: {seconds: 10, handler: "timeUp"}}`. The countdown starts at
the end of the speaker's speech. If the person stays silent for `seconds`, the gateway calls `timeUp({timeout:
{seconds, missed}, request})`, and the speaker says its answer by itself (`say`, `play`, `model`, `continue` with a new
timer). If they answer in time, the words go to `answer` with `timer: {seconds, spent}` (how long they thought).
Instead of a function you can give a ready phrase: `timeout: {seconds, say}`: it is said, and the conversation is
over.

- `seconds` is from 3 to 120; `timeout` only inside `continue`, otherwise the timer is not set (the plugin's journal
  will say so).
- The gateway tolerates two "time's up" in a row; at the third silence it says by itself "Looks like nobody's here,
  I'm finishing" («Похоже, никого нет — заканчиваю»). Do not try to get around it; `missed` tells you when to finish
  earlier.
- Speech by the timer does not extend the 3 minutes of conversation; only the person's words extend them.
- Without "Alice" the speaker listens for about 5 s: with a longer timer, toward the end the person answers with
  "Alice" (the words still go to the game).
- Keep the question number and the score in `kv`: the code's memory does not live between turns.
- Example: `quiz` (Timed quiz («Викторина на время»), `docs` «examples»). Look at it when a timed voice game is asked
  for, and build your own: questions, turns and score by the request, not the example's quiz.

## Schedule, messages, pictures

- A deadline without a person: a rhythm in `contributes.schedules` or `host.bus.call("system/schedule", "set", task)`
  (the link `call:system/schedule`); at the time the function answers `{say}` and/or `{notify}`, and for that it needs
  `call:system/voice` and `call:system/notify`. What can be said ready-made, set as a ready `say` without a function.
  In detail: `docs` «authoring», «Расписание» (schedule).
- `host.bus.call("system/notify", "send", { text })`: a message to the owner; the recipient cannot be chosen.
- Pictures: `await host.files.download(url, name)` (the host in `net:`); in the panel, `useFile(name)` and a card's
  `picture`. On the speaker up to 1 MB per picture and 5 MB for all of them: set `"prefer": "home"` for an app with
  pictures.
- «Через 10 минут выключи свет» ("turn off the light in 10 minutes") is a delayed command of the gateway; a plugin
  needs nothing for it.

## MIDI keyboard

The gateway on the computer hears the keyboard, and a hub on the speaker hears its Turbo's keyboard: the app needs the
link `listen:device/midi` and `"runs": ["pc", "stationServer"]`; only the app's window (`panel.js`) hears it.
Asked to teach playing, a piano, a keyboard, a synthesizer: start from the `midi` template ("MIDI keyboard teacher",
«Учитель на MIDI-клавиатуре»): a widget, a lesson window, melodies, your own from `.mid`, progress, voice. Change it,
do not write it anew.

- In `panel.js`, SDK parts: `useMidi()` (notes: `midi.on(e => …)`, `e.type` is `on`, `off`, `pedal`; an on-screen
  key is `midi.press(n)`), `useSynth()` (sound: `down`, `up`, `pedal`, `playAll`; while `needsTap`, a "Start" button
  («Начать»)), `PianoKeys` (an on-screen keyboard: `from`, `to`, `next`, `wrong`), `readMidiFile`, `melodyOf`,
  `noteName`.
- Notes do not go to the backend and are not written to `kv` on every key: progress in one call at the end of the
  lesson.
- The lesson window listens to the keyboard, not the widget on the desk: the keyboard is open only while it is
  listened to.
- Melodies in the code: only folk and classical ones whose authors died more than 70 years ago; type the notes
  yourself, by the melody. Do not take song lyrics, other people's `.mid` files or arrangements. The person adds their
  own melody as a file.
- How many keys, the leftmost key and "plays by itself" are data (`kv`); the lesson asks for them: only the
  administrator changes settings.
- In the Try-on and the workshop the keyboard is on screen (`midi.state === "example"`); a real one connects after the
  "yes".
- For people: "MIDI keyboard" («MIDI-клавиатура»): «Миди» is also the name of a speaker model.

## The home's folders

DuoWave's home folder is `~/DuoWave` on the computer: Photos, Documents, Videos, Downloads, Pictures, folders the
person made themselves, Music and Tales (read only), Connected («Подключено»: a USB drive, a folder from a disk),
projects. Addresses: `files/home/<folder>/…`, `files/home/Connected/<name>/…`, `files/project/<id>/…`; the link
`call:files/home/Photos/*` (read), `edit:…` (write); the person says "yes" once. Asked for a photo of the day, an
album, "from a folder": start from the `folders` template ("Photo album", «Фотоальбом»: a "photo of the day" card and
a window with a grid). The built-in app Folders («Папки») already walks through folders by voice: do not repeat it.

- `host.files.list(at, { from, limit })`: in pages, folders first, each row with a `kind` (`image`, `text`, `pdf`,
  `doc`, `audio`, `video`, `folder`); `find(at, query)`: by names; `text(at, { part })`: a document's text in parts;
  `preview(at, { size })`: a picture made smaller; `play(at)`: an item for the speaker's player (`{play: [it]}`);
  `copy(from, to)`: a copy into a home folder; `stat(at)`: a folder also has `speak` and `model`.
- The gateway gives a picture to the screen: in a card `picture: { address }`, in a window `useFolderFile(address)`.
  The code itself does not read photos and does not carry base64 to the panel.
- **File names and text aloud only with the folder's `speak`** (`host.files.stat(folder).speak`): Alice's voice is
  spoken by Yandex. Without it, say numbers: "48 photos, they are on the screen".
- A cloud model does not get a folder without its checkbox: the error "the folder is closed to it" («папка ей
  закрыта»); do not get around it.
- Write a real file into a home folder; if the name exists, take "… 2". The trash is the gateway's: what was replaced
  or deleted waits a week.
- Only on the computer: `"runs": ["pc"]`. The Try-on has no home folder: its answers are an example in
  `examples.json`, "bus" (`{ "to": "files/home/Photos", "handle": "list", "result": … }`).

## History and merging

Every draft has a history (steps and versions by hash): your work on one request is one step with the words of the
request; going back and merging are new steps; nothing is erased.

- `history`: steps and versions: the id (7 characters are enough), when, who, what was asked, the marks `draft` and
  `installed`.
- `show_version`: the record's files, or one file as it was; `compare`: the difference between a record and the draft
  or another record.
- `restore_step`: the draft back to a record as a new step. "Put it back as it was before this": to the step before
  the last one.
- "Take … from Tuesday's version": `merge` with that record. The draft's past does not merge by itself; you take from
  it what was asked for (three versions of a file: `merge_state`).
- A merge handed to you: read in `merge_state` the disputed files (the base, our side in the draft, the other side)
  and the requests of both sides. Merge intentions, not lines: keep what was asked for on both sides. Then `check` and
  `finish_merge`.
- **If by meaning it is unclear what to keep, do not guess:** `ask_owner` with a question and 2–4 options ("Tuesday's
  version has …, today's has …. What to keep: the first, the second or both?") and end your answer with this question.
  The answer comes in the next message.
- If you change how saved data is structured (`kv` keys, their shape), raise `dataVersion` in the manifest (an
  integer, from 1): going back to an old version then warns that the old code may not understand the data.

## Host API 2 in one list

`host.http.fetch` (hosts from `net:`), `host.kv` (its own storage), `host.badge` (the number on its row in the menu),
`host.settings`, `host.log` / `console`, `host.bus` (`call`, `ask`, `tell`, `list`), `host.files` (its own folder and
the home's folders by links, `download`), `host.i18n` (`locale`, `languages`, `t`, `pick`, `plural`: languages, above).
`host` has nothing else: everything outside the app is a letter on the bus, and the bus decides it by links. The built-in
packages (`packages/`: `radio`,
`weather`, `news`, `music`, `tales`, `games`, `morning`, `smart-home`, `currency`, `shopping`, `calendar`, `folders`
(folders); their ids are random, `packages/bundled.json`) are living examples on Host API 2; they are not edited, you
make your own copy.

## Themes

A theme is data. Colors: simplest is three per mode, `colors: { dark: { bg, text, accent }, light: { … } }`; the panel
builds the rest of the palette itself. `palette` (tokens of Minimal («Минимал»): `accent-text`, `glass-bg`, …) only to
adjust a single token on top. The background is `backdrop`: a `colors` gradient and 1–3 layers of the panel's live
scenes (`stars`, `snow`, `waves`…), its own per mode or one for both; "starry sky" is `{ dark: { layers:
[{ scene: "stars" }] }, light: null }`. Also `layout` (`desk` or `sidebar`), `density`, `font`, `radius`. A theme
comes from the world the request names: its colors for both modes (the template's green is a stand-in: "Check" says so
while it stays), scenes only when that world has them, and its font, radius and density when it has its own. `docs`
«home» names the home's themes with their colors and backdrops: a new theme is not their copy. Your own layout or your own drawing is code already, a panel plugin, not a theme. Text
must read: the contrast of `text` to `bg` from 4.5; the check will verify it. Reference: `docs` «themes».

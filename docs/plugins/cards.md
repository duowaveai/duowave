# Cards and windows

A widget on the panel's desk comes in two kinds (docs/plans/bus.md, section «Пульт», "Panel").

What is drawn where (the desk, inside a chat's answer, under it, «Сейчас», a phone, the voice), and what only the hub
sets around a card (its frame, «из «…»», a work's state, «⋯»), is in
[docs/architecture/cards.md](../architecture/cards.md).

- **Card**: data. A `backend.js` function returns JSON made of the panel's parts, and the panel draws them itself.
  No app code runs in the panel: a card is light, safe and the same on the desk, on a phone, in a chat and by voice
  (`say`). This is the default kind.
- **Window**: your own drawing: `panel.js` (the panel SDK, docs/plugins/panel-sdk.d.ts). It runs in an isolated
  frame: without the person's sign-in, without the panel's storage, without network (`connect-src 'none'`); it
  reaches the gateway only through the panel's bridge: to the functions of its own `backend.js`, to its own pictures,
  to its own MIDI keyboard.

## Card or window: four questions

1. Do you need your own drawing: a canvas, a game, a drawing app, a diagram that is not among the parts? (A nice
   background is not a reason: on the desk every widget stands in the desk's frame, below.)
2. Do you need input finer than a field and buttons: dragging, on-screen keys, a MIDI keyboard?
3. Do you need motion more often than once a second: animation, notes under the fingers?
4. Do you need sound in the panel?

All "no": a card. Even one "yes": a window. `check` warns when `panel.js` only shows rows and buttons: it could be a
card. An example of a game window is the built-in “Neon snake” («Неоновая змейка»; for the agent: `docs`, topic
`game`); its neon is its own look, not a rule.

The kit has no part for it (a funnel, a map, a grid of days over a year): also a window. Do not invent your own card
fields: the panel will not draw them, and `check` will name them. Tell the person why it is a window, in one sentence:
“The card has no part for a funnel, so I'll make a window.” The gateway records which parts were asked for (event
`kit.missing`), and the kit grows from these requests.

## Two kinds of window

**`window.html`**: a page of your own HTML and CSS in the MCP Apps format. Make new windows with their own markup this
way.

- It lies in the package root and is declared in `contributes.panel.window` (`true` or
  `{icon, screen, tile, prefersBorder}`): its own screen (`screen`, yes by default) and/or a tile on the desk
  (`tile: {size, sizes?, initial}`: the size it lands in, `large` when not said, and the sizes it takes, small, wide and
  large when not said; below, «On the desk»).
- Everything is inside the page: styles and scripts inline, pictures as `data:` or `duowave_file`. The window has no
  network of its own: no `fetch`, no `<script src>`, no fonts or pictures by link. Data comes only through the app's
  functions: `await duowave.call("list", {...})`, and the name must be in `contributes.panel.calls`.
- Colors are CSS variables the panel provides (`--color-background-primary`, `--color-text-primary`,
  `--color-border-primary`, `--font-sans`, `--border-radius-lg` …). More: `duowave.call("duowave_theme")`:
  `{mode, theme, glass, tokens, series}`. The panel's language is `duowave.context.locale`, the app's languages are
  `duowave.call("duowave_language")`. A picture of your own package:
  `img.src = (await duowave.call("duowave_file", { name: "logo.png" })).url`.
- The panel puts the `window.duowave` helper into the page itself: `ready`, `context`, `call(name, args)`,
  `on("context", fn)`, `fullscreen(on)`. A page with its own `App` class from ext-apps sets
  `window.DUOWAVE_OWN_BRIDGE = true`, and the helper stays silent.
- Height. On the desk a tile has the fixed box of its size (below, «On the desk»), and a page taller than its box
  scrolls inside. On its own screen a page sized by its content (a list, a form) grows by itself, and a page that fills
  the whole frame (`html, body { height: 100% }`, a map, a chart over the whole area) gets 640 points. Make the page
  flexible: it fills what it is given, and long content scrolls inside.
- For the speaker, a page is up to 512 KB. A window cannot write to the chat yet.

Example: `docs` "examples", `window-tally` (“Home chores”, «Дела дома»): a list with a field and buttons, `backend.js`
with `list`, `add`, `done` in `host.kv`.

**`panel.js`**: for what only the panel SDK gives: kit parts as components, MIDI, `Model3D`, `PianoKeys`, media, long
tasks. Its type is `docs/plugins/panel-sdk.d.ts`, topic `panel`.

## A card in the manifest

```json
{
  "api": "^2",
  "contributes": {
    "panel": {
      "calls": ["today", "done", "add"],
      "cards": [
        { "id": "today", "title": "Дела на сегодня", "function": "today", "size": "small", "initial": true,
          "refreshS": 300 }
      ]
    }
  }
}
```

- `function`: a `backend.js` function from `contributes.panel.calls`; it returns the card.
- `size`: the size it lands in on the desk, `small` (default), `wide`, `tall` or `large` (a `large` from before the grid
  lands wide); a card takes all four, and the person changes it with «⋯». `initial`: on the desk right away;
  `refreshS`: re-read every that many seconds (not more often than once in 10 s). Without it the card is re-read when
  the app's data changes (`host.kv.set`), so the card function writes nothing.
- `icon`: the name of a panel icon: `weather`, `music`, `timer`, `list`, `coins`, `globe`, `heart`, `speaker`,
  `sparkle`, `package`.
- `plain`: `true` means the panel draws the card in the theme, without its `look`. “Try-on” («Примерка») set it once
  with its two looks; it shows every size now, and an old `plain` stays as it was. Do not set it yourself.

## On the desk: one frame, four sizes

Every widget on the desk stands in the desk's own frame: glass in «Стекло», solid in «Минимал», its name small at the
top left, «⋯» on hover. A card or a tile draws no frame, background, shadow or glow of its own, and `bare` is not
honoured on the desk any more: the frame goes around everything.

The desk is a grid of square cells, 76 points with 16 between them on a computer. A widget takes one of four sizes:

| Size | Cells | Box on a computer, points |
|---|---|---|
| `small` | 2 × 2 | 168 × 168 |
| `wide` | 4 × 2 | 352 × 168 |
| `tall` | 2 × 4 | 168 × 352 |
| `large` | 4 × 4 | 352 × 352 |

A phone has four columns of the same cells, the cell as wide as the screen allows, and sizes of its own (smaller by
default). Loading, an empty card and an error show inside the box: a widget keeps its size and its neighbours never
move.

A card takes all four sizes, and the panel shows the parts that fit:

- `small`: the head (`big`, `delta`, `cap`) and the first part;
- `wide`: the first two parts side by side;
- `tall`: the first part and a list under it;
- `large`: all the parts.

So the most important part goes first. The card function answers the same at every size: the panel shows more or less
of it.

A tile (`desk.widgets` in `panel.js`, or `contributes.panel.window.tile`) says the size it lands in (`size`) and may say
the sizes it takes (`sizes`, one or more of the four; its `size` among them). Without `sizes` it takes small, wide and
large. The desk tells a tile its size and its box: the box does not grow with the content, and what is taller scrolls
inside. Draw it for each size it takes.

## The function's answer is a card

An object of parts (or `{ "card": { … } }`). Any part may be left out. A part that is not in the list below is not
drawn by the panel, and `check` names it.

```js
export function today() {
  const tasks = host.kv.get("tasks") ?? [];
  return {
    big: String(tasks.length),
    cap: "дел на сегодня",
    rows: tasks.map((task) => ({
      text: task.text,
      mark: task.done ? "done" : "on",
      tap: "done",
      with: { id: task.id },
    })),
    input: { placeholder: "Новое дело", submit: "add" },
    empty: "Дел на сегодня нет.",
    say: `На сегодня дел: ${tasks.length}.`,
  };
}
export function done({ id }) { /* … отметить … */ return today(); }
export function add({ text }) { /* … добавить … */ return today(); }
```

- A tap calls a function from `contributes.panel.calls` with `with`. People tap a row (`tap`), the buttons at its end
  (`actions`) and its switch (`toggle`), a tile, a button, an item's buttons, a feed entry, a card's choice and
  switch, and a field sends `submit`. For a field the function gets `{ text }`, for a choice `{ id }`, for a card's
  switch `{ on }`, for a row's switch `{ on, ...with }`, where `on` is the new position. An answer that is a card
  takes the old card's place; an answer that is not a card makes the card re-read. `check` verifies that each such
  function is in `calls`.
- Time in rows and the feed (`time`) is ISO: the panel writes «14:05» for today, «12 нояб.» (Nov 12) for another day.
- `mark` of a row: `on`, `off`, `warn`, `done`.
- `say`: your own sentence for voice and chat; without it the card is retold from its parts (title, number, caption,
  rows, the last values of series, the donut's shares, the first feed entries, item names, the file). What a chart
  means (growth over last week) only your own `say` can tell: write sums and percents in it with words, «18420
  рублей» ("18420 rubles"), «на 6 процентов больше» ("6 percent more").

## The card's look

The look starts from the task and the home, not from a list of looks. The whole principles: `docs` "principles";
things by kind: `docs` "recipes/work-panel", "recipes/tracker", "recipes/study", "recipes/home", "recipes/game",
"recipes/teacher".

- A card without `look` stands in the desk's material and follows the panel's theme: its background, text and accent,
  in light and in dark. This look always fits, and most cards keep it.
- Colour by meaning: on the desk a card has a background of its own only when the background says something, and
  there are two: a sky (the weather, the time of day) and a picture of the content (a cover, a photo, a poster, a
  map). The test: does the background change with what the card shows? A colour that is always the same is
  decoration: leave `look` out. A colour that follows the data but is no sky and no picture (green when a price is up)
  is no background either: up and down stay on the numbers (`tone`).
- The panel draws the sky still, in its own sky colours by day and by night, and the picture full under a veil; text
  on either is light. The app only names them, no app code runs in the panel.
- `look.colors` and the decorative scenes (`aurora`, `waves`, `bubbles`, `sparkles`, `grid`) are not drawn on the
  desk, and the Workshop's check refuses them in a desk card of new work. A card in a chat still draws them; an
  installed app's old values stay accepted.
- The person's words («строго» "strict", «ярко» "bright", «как газета» "like a newspaper") shape what the card shows
  and in what order; the desk's frame stays. «Сделай красивее» ("make it prettier") and «сделай в теме» ("make it in
  the theme") change how the content reads, not the data and not the logic.

```js
return {
  big: "+7°",
  cap: "дождь · ветер 4 м/с",
  tiles: [{ label: "завтра", value: "+5°" }],
  look: { scene: "rain" },
};
```

- `scene`: a sky from the list below (`sun`, `clouds`, `rain`, `storm`, `snow`, `fog`, `stars`), for a card about the
  weather or the time of day. The rest of the list is decoration, drawn only in a chat.
- `picture`: a picture of the content, from your own folder `{name}` (`await host.files.download`) or from the home's
  folder `{address}`.
- `colors`: 1–3 `#rrggbb` colors of a gradient, close in brightness: only a chat card draws them.
- `ink`: the text color of a chat card, `light` or `dark`; on the desk text on a sky or a picture is always light.
- The look changes with the data: the weather changed, so the sky changed; the card function returns it every time.

### Colors of charts and shares

The panel takes the colors of series, shares, the line and bars from the theme: from its three colors it makes a
palette (Material Color Utilities) for light and for dark, with the needed contrast to the card's background. The
first series is in the accent's colors, the next ones in order, up to six. A card does not name colors. When a color
means something, a series, a share, a line or bars have `tone`: `up` is good (green), `down` is bad (red), `flat` is
level (gray). Good is not always up: two fewer open complaints is `up` with the text «−2». Color never speaks alone:
a change has a sign and an arrow, a row has a word. On your own `look` the series stay readable: the panel lightens
or darkens them itself.

## Parts

The list of parts with what each looks like is below, at the end; the gateway gives it
(`crates/duowave-apps/src/bus/cards.rs`): it is one list for the panel, the phone and the chat. A part is missing
but needed: that is a window, or a new part for everyone (it is added to the gateway and to the panel,
`panel/src/cards`).

### `series`: series over time

`{kind?, unit?, labels?, lines}`, or `tabs` instead of `labels` and `lines`.

- `kind`: `line` (default), `bars` or `stacked` (stacked bars: parts of a whole over time), one for all tabs.
- `unit`: up to 12 characters; the panel writes it after the value under the finger: «₽», «ч» (hours), «шт.»
  (pieces).
- `labels`: captions under the axis, each up to 20 characters.
- `lines`: 1–4 series `{name, points, previous?, tone?}`: a name up to 40 characters; `points` are numbers, up to
  200 for `line` and up to 60 for `bars` and `stacked`. `previous` is the previous period: for a line, a dashed line
  of the same color; for bars, a pale bar behind; `stacked` has no previous period.
- `tabs`: 2–3 tabs `{name, labels?, lines}` above the chart: a name up to 20 characters; each tab has its own
  captions, so `labels` is not set next to `tabs`. A tab is the same question over another period or in another
  breakdown.

Under the finger: the caption and the value of each series with its unit, and of the previous period. A legend with
the series names appears when there are two or more series or there is a previous period. By voice without `say`:
the last value of each series of the first tab.

```json
{ "series": { "kind": "bars", "unit": "₽", "tabs": [
  { "name": "Неделя", "labels": ["Вт", "Ср", "Чт", "Пт", "Сб", "Вс", "Пн"],
    "lines": [{ "name": "Выручка", "points": [15200, 13800, 16900, 17400, 16100, 17200, 18420],
                "previous": [14100, 14600, 15800, 16200, 15900, 16400, 17380] }] },
  { "name": "Месяц", "labels": ["3 недели назад", "2 недели назад", "Прошлая", "Эта"],
    "lines": [{ "name": "Выручка", "points": [101800, 98500, 110380, 115020],
                "previous": [95200, 97400, 99900, 100600] }] }
] } }
```

### `donut`: a ring of shares

`{parts, value?, text?}`. `parts`: 1–6 shares `{label, value, tone?}`: a caption up to 40 characters, the value is a
number from 0; the panel computes the percents itself. `value`: up to 20 characters, big in the middle; `text`: up to
40, under it. Beside it, a legend «caption · percent», as in `shares`. More than six shares: rows by size are better.
By voice without `say`: the shares in percents.

```json
{ "donut": { "parts": [{ "label": "Сайт", "value": 62110 }, { "label": "Маркетплейсы", "value": 35660 },
  { "label": "Опт", "value": 17250 }], "value": "54 %", "text": "Сайт" } }
```

### `feed`: a feed of who, what, when

Up to 20 entries `{who, text, time?, picture?, count?, tap?, with?}`: `who` up to 60 characters, `text` up to 300,
`time` ISO or words (up to 40), `picture` a `{name}` from your own folder or `{address: files/…}`, small on the right,
`count` an integer from 0, a small number beside it (replies, photos). With `tap` the entry becomes a button. The
panel draws a circle with the first letter of `who` (its color from the palette by the name), the name, the time and
the text. Newest first. By voice without `say`: the first entries, who and what.

```json
{ "feed": [
  { "who": "Бариста", "text": "Смена закрыта. Касса сошлась до рубля.", "time": "2026-12-07T09:10:00Z", "count": 3 },
  { "who": "Повар", "text": "Блюдо дня: тыквенный суп.", "time": "2026-12-07T05:35:00Z" }
] }
```

### `rows`: rows

`[{text, value?, time?, delta?, mark?, who?, actions?, toggle?, tap?, with?}]`, up to 50, text up to 200 characters.

- `who`: up to 60 characters; a circle with the first letter at the start of the row (who asks, whose turn it is).
- `actions`: up to 2 buttons at the end of the row `{text, tap, with?, tone?}`, words up to 24 characters:
  `tone: "main"` is filled, `"danger"` is red, without `tone` it is plain.
- `toggle`: a switch at the end of the row `{on, tap, with?}`, for something that stays on (a rule, a reminder). A
  tap calls `tap` with `{ on, ...with }`.
- A row has either `actions` or `toggle`. The row's own `tap` stays: then the text is the row's button, and the
  buttons or the switch are beside it, separate.

```json
{ "rows": [
  { "who": "Кассир", "text": "Вернуть гостю деньги за заказ 418", "time": "2026-12-06T07:00:00Z",
    "actions": [{ "text": "Одобрить", "tap": "decide", "with": { "id": "refund", "yes": true }, "tone": "main" },
                { "text": "Отклонить", "tap": "decide", "with": { "id": "refund", "yes": false },
                  "tone": "danger" }] },
  { "text": "Пить воду", "value": "каждые 2 часа", "toggle": { "on": true, "tap": "turn", "with": { "id": "water" } } }
] }
```

### `line` and `bars`: a line and bars

`line`: `{points, area?, tone?}`, up to 200 points; `bars`: `{points, labels?, tone?}`, up to 60. Without `tone`, the
color of the theme palette's first series; `tone` only when the color means something. A small line under a number
does without axes.

```json
{ "big": "18 420 ₽", "delta": { "text": "+6 %", "tone": "up" }, "cap": "к тому же дню прошлой недели",
  "line": { "points": [17380, 15200, 13800, 16900, 17400, 16100, 17200, 18420] } }
```

### `model3d`: a 3D model people turn

`{name}`: a `.glb` file from your own folder (`models/stand/model.glb`), or `{address: files/….glb}` from the home's
folder through the app's connection to it; `poster?: {name}`: a picture shown while the model loads and where 3D is
not drawn; `caption?`: a caption. The panel draws the model with its shared 3D viewer
(`panel/src/media/model3d.tsx`, three.js as a separate chunk, loaded only when the model is on screen): turn it with
a finger or a mouse, zoom in; it slowly turns by itself until touched; «⤢» opens it full screen in the panel. Only
glTF binary (`.glb`, any 3D program writes it), up to 20 MB. A gateway older than this part will not draw it: an app
with its own program learns the gateway's parts from the environment (`DUOWAVE_CARD_PARTS`) and, where there is no
`model3d`, sends `picture` with the same picture instead. Example: “3D models” («3D-модели»,
`docs/plans/models-3d.md`).

```json
{ "model3d": { "name": "models/stand/model.glb", "poster": { "name": "models/stand/views.png" },
  "caption": "Подставка, 80 × 100 × 120 мм" } }
```

### `items`: things as rows (films, goods, tickets)

`[{title, sub?, value?, picture?, link?, progress?, picked?, button? or buttons?}]`, up to 10. Each item is a row: on the left
a small picture (`picture`: a `{name}` from your own folder or `{address: files/…}` from the home's folder), the name
(`title`, up to 120 characters), under it a line (`sub`, up to 200) and the link's site; on the right a value
(`value`, up to 40: a price, a rating, a time) and a button (`button: {text, tap, with?}`: words up to 40 characters,
a function from `contributes.panel.calls` and what to pass to it). `buttons`: up to two such buttons instead of one
`button`; an item has only one of the two. `progress`: a number from 0 to 1, a thin bar under the name: how much is
done. A link (`link`) is `https://` only, up to 2000 characters: under the name the panel writes its site
(«kinopoisk.ru») and opens it in the person's browser. By voice, items are named by their titles: «Фильмы на вечер:
«Тихий берег», «Звёздный почтальон» и «Последний рейс»» ("Films for tonight: …"), up to five, then «и ещё 3» ("and 3
more"); the “Brain” («Мозг»), which answers questions about the card, gets up to ten, with their lines, values,
progress and links. `check` names each wrong item in one line: `items[2].link: только https://`.

`picked: true` marks the one thing taken of the list, as one of three flights: at most one item has it. The panel rings
it and writes «выбрано» ("picked"); a question's peek shows it first. By voice the picked thing is said alone:
«Выбрано: TAP, 07:10, 424 €» ("Picked: …").

```json
{ "items": [
  { "title": "Тихий берег", "sub": "драма, 2024", "value": "8,1", "picture": { "name": "posters/1.jpg" },
    "link": "https://www.kinopoisk.ru/film/1/",
    "button": { "text": "Сеансы", "tap": "sessions", "with": { "id": 1 } } },
  { "title": "Звёздный почтальон", "sub": "комедия, 2023", "value": "7,4" }
] }
```

```json
{ "items": [
  { "title": "Вода", "sub": "5 из 8 стаканов", "progress": 0.63,
    "buttons": [{ "text": "+1", "tap": "add", "with": { "id": "water", "step": 1 } },
                { "text": "−1", "tap": "add", "with": { "id": "water", "step": -1 } }] }
] }
```

### `table`: a table to compare

`{head, rows, picked?}`: `head` is up to 6 column heads, `rows` up to 12 rows of as many cells, a cell is text up to
60 characters, and `picked` is the index of the row taken, from zero. The first column names the row. The panel draws
the table at the card's width; narrow, it scrolls sideways and the first column stays. The picked row is ringed with
«выбрано» ("picked"). Inside an answer a table does not fit: the whole card stands under the answer. In a question's
peek and by voice the picked row is said with its heads, «Выбрано: Eufy X8: шум 55 дБ, цена 389 $» ("Picked: …"); with
none picked, the voice names the rows by their first cell. `check` says what is wrong:
`table.picked: номер строки с нуля, меньше 3`.

```json
{ "table": {
  "head": ["Модель", "Шум", "Цена"],
  "rows": [["Eufy X8", "55 дБ", "389 $"], ["Roborock S8", "67 дБ", "499 $"], ["Dreame L10", "62 дБ", "349 $"]],
  "picked": 0
} }
```

### `file`: a file people open and save

`{address, title?, size?}`: `address` is a file from the home's folders (`files/home/…`, `files/project/…`), not from
the app's folder and not from a personal one; `title`: your own name for it (up to 200 characters); `size`: the size
in bytes. The panel draws the file like a file in the chat: a picture (JPEG, PNG, WebP, GIF) small, any other file as
a sheet with its kind ("PDF", "spreadsheet", "document", "text"), name and size. Under it, two buttons:

- “Open” («Открыть»): the computer opens the file with its own program. Only from this computer, and only documents
  and pictures (PDF, CSV, XLSX, DOCX, TXT, MD, JPEG, PNG, WebP, GIF): anything that runs never opens from a card. On a
  phone, the panel's viewer shows a picture.
- “Save to “Documents”” («Сохранить в «Документы»»): a copy into the home's “Documents” folder; if the name is taken,
  «отчёт (2).pdf» ("report (2).pdf").

If the file is gone, the card says so. By voice: «Файл «Отчёт за ноябрь»» ("File “November report”").

```json
{ "file": { "address": "files/home/Documents/отчёт.pdf", "title": "Отчёт за ноябрь", "size": 48213 } }
```

## Parts in a window

A window draws the same parts with the panel SDK's components (docs/plugins/panel-sdk.d.ts; for the agent: `docs`
"panel"): `Parts` draws a whole card from any parts, and `Series`, `Donut`, `Rows` and `Feed` each draw one part
under its name. A tap on a button, a row, a switch or a feed entry calls `onTap(function, what to pass)`; without
`onTap` the parts only show. They draw in the theme's colors, light and dark, without `look`. So a window keeps one
style with the desk, and your own HTML and CSS are needed only for what the kit does not have.

## All parts

When the gateway gives this guide (`docs` "cards"), its list of parts follows here, each with what it draws, then the
scenes, the skies first, and what each size shows:

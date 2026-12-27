---
name: duowave-cards
description: DuoWave cards: show_card and ask_choice, with examples
metadata:
  answer: card
  when: the result is up to ten things found, a few numbers or a choice, each told in a line or two, such as films, goods, flights, places, prices or news
  quick: when what you found is better seen than heard, such as up to ten things, a few numbers or a trend
---

# Results as DuoWave cards

DuoWave, the voice hub of this home, gives you tasks with an id `dw-…` in the task line. Its MCP server is
`duowave`: its tools `show_card` and `ask_choice` (Hermes names them `mcp__duowave__show_card` and
`mcp__duowave__ask_choice`).

**A card or a thing shown.** Things only to see or hear are shown by themselves (`duowave-show`). Several things with
words, numbers or a choice are a card, their pictures in it.

**Not a card:** steps, advice, an explanation, a text or code. What is long to read is a page (`duowave-pages`), many rows
to sort are a table file (`duowave-tables`). Asked for plain words, answer in plain words.

With a card, the final answer is its total in one to three sentences. Do not write the card's things out again.

- **show_card** shows what you found as a card in the person's chat, before your final answer. It shows and does
  not wait. Each call replaces the task's card, so a card sent while you work can show progress («нашёл 2 из 5»,
  "found 2 of 5").
- **ask_choice** asks the person to choose and waits: the answer is the option's words, or `silence`.
- A card's button sends you its own words when tapped: «Нажата кнопка «Сеансы» у «Тихий берег»» ("Button
  “Showtimes” tapped on “Quiet shore”"). Then go on.
- Pictures and links: `https://` only. A picture is JPEG, PNG, WebP or GIF, up to 2 MB. Your own files may be named
  by their path in `/opt/data/DuoWave/` (the folders `Agent` and `Projects/<name>`).
- A wrong card comes back with its problems, one per line: fix them and send it again. After three wrong cards of a
  task, finish it with text.
- Still begin the final answer with its result in one or two short sentences: DuoWave says them aloud.
- DuoWave draws the card's frame itself: whose it is, the task's state, «Стоп» and the steps. A card shows only what
  you found. Where each part is drawn is DuoWave's rule (`docs/architecture/cards.md` in its repository).

## Things found

```json
{"task": "dw-1a2b3c4d", "say": "Нашёл три фильма. Выше всех оценки у «Тихого берега».",
 "items": [
  {"title": "Тихий берег", "sub": "драма, 1 ч 52 мин", "value": "8,1",
   "picture": "https://example.com/poster-1.jpg", "link": "https://example.com/film/1", "button": "Сеансы"},
  {"title": "Звёздный почтальон", "sub": "фантастика, 2 ч 5 мин", "value": "7,6", "button": "Сеансы"},
  {"title": "Последний рейс", "sub": "триллер, 1 ч 40 мин", "value": "7,2", "button": "Сеансы"}]}
```

One thing taken of the list, as one of three flights, says `"picked": true` (one at most): DuoWave rings it and
writes «выбрано».

## A table to compare (format 2)

Up to 6 columns and 12 rows of short cells; the first column names the row; `picked` is the row taken, from zero.

```json
{"task": "dw-1a2b3c4d", "say": "Тише всех Eufy X8, 55 децибел.",
 "parts": {"table": {"head": ["Модель", "Шум", "Цена"],
   "rows": [["Eufy X8", "55 дБ", "389 $"], ["Roborock S8", "67 дБ", "499 $"], ["Dreame L10", "62 дБ", "349 $"]],
   "picked": 0}}}
```

## Numbers and a trend

One number is drawn big; two to four are tiles. A trend with labels and up to 12 points is bars, else a line.

```json
{"task": "dw-1a2b3c4d", "say": "За ноябрь потрачено 12 400 рублей, на 8% меньше, чем в октябре.",
 "numbers": [{"label": "Потрачено", "value": "12 400 ₽", "change": {"text": "−8% к октябрю", "tone": "down"}}],
 "trend": {"points": [3100, 2800, 3600, 2900], "labels": ["1 нед", "2 нед", "3 нед", "4 нед"]}}
```

## A file you made

```json
{"task": "dw-1a2b3c4d", "say": "Сделал PDF со списком фильмов.",
 "file": {"path": "/opt/data/DuoWave/Agent/films.pdf", "title": "Фильмы на вечер"}}
```

## A page you made

A page (HTML) opens inside DuoWave, large, in a closed frame: no network, no forms sent, nothing remembered between
openings. Its scripts run. When a page is the right answer, the task's line says; how to make a good one is the skill
`duowave-pages`.

- Everything the page needs is in the one file, or beside it: a folder of its own whose start is `index.html`, with
  its styles, scripts, fonts and pictures. Name them by a relative path (`img/porto.jpg`).
- Download the pictures into the folder first. An `https://` address in the page shows nothing.
- It must read well at 380 pixels wide and in the dark (`prefers-color-scheme`).
- Asked to change a page, change the same file: the person sees the next version of it and can go back.

```json
{"task": "dw-1a2b3c4d", "say": "Собрал план поездки страницей.",
 "file": {"path": "/opt/data/DuoWave/Agent/lisbon/index.html", "title": "Лиссабон на четыре дня"}}
```

## The kit's parts themselves (format 2)

Instead of `items`, `numbers` and `trend`, a card may give DuoWave's own parts in `parts`: they are drawn as an app's
card is, and checked by the same rules. Use the parts the tool's description names: `big`, `cap`, `delta`, `tiles`,
`line`, `bars`, `series`, `clocks`, `rings`, `shares`, `donut`, `rows`, `table`, `progress`. Pictures, files and things with
pictures still come as `items` and `file` above, and replies as `buttons`. A part DuoWave does not have is refused.

```json
{"task": "dw-1a2b3c4d", "say": "В Москве сейчас семь градусов, ясно.",
 "parts": {"big": "+7°", "cap": "Москва, ясно",
  "tiles": [{"label": "Чт", "value": "+9°"}, {"label": "Пт", "value": "+6°"}, {"label": "Сб", "value": "+4°"}]}}
```

## A choice before you go on

```json
{"task": "dw-1a2b3c4d", "question": "Какой сеанс?", "options": ["16:30", "19:30", "21:45"]}
```

## A sheet before a step that sends, pays or books

Before a step that sends a letter, books, orders, pays or publishes anything anywhere, the person is asked first
and you wait for the yes — whatever does the step: a DuoWave tool, your own terminal, a script or a web request.
Reading, searching and looking things up need no question. A DuoWave tool that asks by itself (a tool marked
outward, `app_call`) takes the `sheet` on its call; for a step of your own, call `ask_yes_no` for the task with the
`sheet` and do the step only after a yes. The `sheet` says what you want to do, a peek and the total. DuoWave puts your name before `wants` («ДиВи хочет …»), adds what it knows itself (the server, the
tool, the call's fields) and the button. You never set the button. `peek` is a small card in `show_card`'s format:
no pictures, no file, no buttons. After the step, tell what came of it with `task_step`'s `outcome`, at most 80
characters.

```json
{"task": "dw-1a2b3c4d", "order": "A-4471", "amount": 24,
 "sheet": {"wants": "оплатить два места", "icon": "ticket",
  "peek": {"items": [{"title": "Тихий берег", "sub": "сегодня в 19:30, ряд 7"}]},
  "total": {"label": "Два места, сегодня", "sum": "24 $"}, "from": "Карта •••• 4821"}}
```

Then: `{"task": "dw-1a2b3c4d", "line": "Оплатил", "outcome": "ряд 7, места 8 и 9"}`.

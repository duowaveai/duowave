# Recipe: work panel («Рабочая панель»)

## When it fits

A café, a shop, a small firm, a team or a project wants to see how things go and to act on what waits. People look
many times a day for a few seconds, between other work, often from a phone. The panel answers three questions:

- How are we doing today? Numbers.
- Where is it going? Charts.
- What needs me now? Lists with actions.

It is another recipe when the person counts something of their own (`tracker`). A report read once a month is an
answer in words or a file. A tool with screens of its own, like a till or a booking calendar, is an app.

## Parts

| The question | Parts |
|---|---|
| How much today, against what | `big`, `delta` with its base in `cap`, a small `line` |
| How it moves, against the period before | `series` with `previous`, and `tabs` for «Неделя», «Месяц», «Каналы» |
| What the whole is made of now | `donut`, or `shares` for a thin bar |
| What waits for a «да» | `rows` with `who`, `time` and two `actions` |
| What the team did | `feed` |
| Which rules run by themselves | `rows` with `toggle` |
| What is being made and how far | `items` with `progress` and up to two `buttons` |

## On a desk

- The shape `desk` proposes a set of three to six widgets and asks where the data comes from: «Сделаю пять
  виджетов: выручка, заказы, гости, график за неделю и то, что ждёт вашего «да». Откуда брать данные?».
- One widget answers one question. Numbers come first, then charts, then lists. Each new widget lands where the
  «Новый виджет» tile stands, and only the person moves widgets.
- The data comes from the business's own system (`net:` and a secret key in `settings`), from what people say
  (`host.kv`), or from files in the project's folder (`files/project/<id>/…`). A slow source goes through a
  schedule into `kv`, and the card only reads `kv`.
- A widget made in a project chat goes on the project's desk, which everyone in the project sees. Keep one person's
  private data off it.

## The look

- Plain cards in the theme suit a working desk best. A dressy look stays calm: deep tones of the theme's accent, no
  moving scene.
- Colour means something only through `tone`: a gain is `up`, a loss is `down`. A growing count of refunds is
  `down`.
- The tiles of one desk speak one language of numbers: the same unit, the same rounding, the same base of change.

## Example card

A number tile, as a Russian home gets it:

```json
{
  "big": "18 420 ₽",
  "delta": { "text": "+6 %", "tone": "up" },
  "cap": "к тому же дню прошлой недели",
  "line": { "points": [17380, 15200, 13800, 16900, 17400, 16100, 17200, 18420] },
  "say": "Выручка сегодня 18420 рублей, на 6 процентов больше, чем в тот же день прошлой недели."
}
```

Whole apps in `docs` «examples»: `revenue` (the tile, a chart with tabs and the previous period, the channels in a
`donut`), `approvals` («Ждёт вашего «да»» with two actions a row and «Вернуть») and `team` (the team's feed).

## When to move to a window

- a funnel, a cohort table, a map of deliveries, a board where cards are dragged, a table with sorting and filters;
- more than four series at once, or zooming into a chart;
- a live queue that changes more than once a second.

Tell the person why: «В карточке нет детали для воронки, сделаю окошко».

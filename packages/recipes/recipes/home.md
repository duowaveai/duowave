# Recipe: home («Дом»)

## When it fits

Things of the whole home that everyone in it sees: chores and whose turn it is, shopping, plants, bills that are
due, the day of the children, the home's news. People see them in passing, on a wall tablet or a phone, at any hour,
children too. The card answers: what needs doing now, and who does it.

It is another recipe when the thing belongs to one person (`tracker`) or to a business (`work-panel`).

## Parts

| The question | Parts |
|---|---|
| What needs doing, and whose turn it is | `rows` with `who`, `time` and one action («Сделано») |
| What stays on | `rows` with `toggle` («Выносить мусор по вторникам») |
| What happened at home | `feed` |
| When it ends | `rings` (the washing ends in 40 minutes), `clocks` |
| What to cook | `items` with a picture and one button |
| A shared goal | `big` with `cap`, `progress` |

## On a desk

What needs doing today comes first among the lists, with the countdowns beside it. A home desk wants a few cards
with big words rather than many small ones.

## The look

- A home card may set a mood through what it shows: the sky behind the weather, the photo of the dish on its recipe.
  The desk draws only a sky or a picture of the content.
- Big words and few items: a child reads the card from across the room. An icon goes with a word.
- A wall tablet is seen by guests too. Health, money and private notes stay off the home's shared cards.
- At night the wall tablet is dark. A picture with big bright surfaces glares: choose a calm one.

## Example card

As a Russian home gets it:

```json
{
  "rows": [
    { "who": "Дежурный", "text": "Полить цветы на балконе", "time": "2026-12-07T15:00:00Z",
      "actions": [{ "text": "Сделано", "tap": "done", "with": { "id": 3 }, "tone": "main" }] },
    { "who": "Повар", "text": "Ужин к семи", "value": "Готово", "mark": "done",
      "actions": [{ "text": "Вернуть", "tap": "undo", "with": { "id": 4 } }] },
    { "text": "Напоминать вынести мусор по вторникам", "toggle": { "on": true, "tap": "remind", "with": { "id": 5 } } }
  ],
  "say": "Дома ждёт одно дело: полить цветы на балконе."
}
```

Whole apps in `docs` «examples»: `habits` (reminders with switches) and `team` (a feed, which serves the home's news
as well).

## When to move to a window

- a plan of the flat with rooms to tap, a drawing board for children, a wall of photos (`docs` «examples» →
  `folders`);
- a player with its own controls and sound;
- a game (the `game` recipe).

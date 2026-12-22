# Recipe: tracker («Трекер»)

## When it fits

A person counts something of their own over days: water, steps, sleep, reading, money spent, savings, a habit, the
watering of plants. They look once or twice a day for a few seconds, often in the morning and in the evening. The
card answers: how much is done today, what is left, and am I on track this week.

It is another recipe when the numbers belong to a business (`work-panel`) or to the whole home (`home`).

## Parts

| The question | Parts |
|---|---|
| How much today | `big` («2 из 3») with `cap`, or `progress` |
| Each habit and what is left | `items` with `progress` and up to two `buttons` («+1», «−1») |
| This week against the last | `series` of kind `bars` with `previous` |
| Where the money went | `donut` by category, up to six |
| Reminders | `rows` with `toggle` |
| A quick note | `input` («Сколько потратили?») |
| A countdown | `rings` (the fast ends in two hours) |

## On a desk

Today's number first, the week's bars next, the habits and reminders last. One tracker is usually one to three cards.
Adding by voice is the app's phrase or tool («запиши стакан воды»). The card shows the count and has a button for
the same act.

## The look

- A personal card may carry more feeling than a working one through its words and its picture, and the progress
  stays readable. The bars take the theme's colours, and red appears only for «over the budget».
- A finished day may get one small moment, such as the word «Сделано». No celebration on every tap.
- A reminder says when, in the home's way of writing time: «в 21:00», «с 9 до 21».

## Example card

As a Russian home gets it:

```json
{
  "big": "2 из 3",
  "cap": "привычки на сегодня",
  "items": [
    { "title": "Вода", "sub": "5 из 8 стаканов", "progress": 0.63,
      "buttons": [{ "text": "+1", "tap": "add", "with": { "id": "water", "step": 1 } },
                  { "text": "−1", "tap": "add", "with": { "id": "water", "step": -1 } }] },
    { "title": "Чтение", "sub": "30 из 30 минут", "value": "Сделано", "progress": 1 },
    { "title": "Растяжка", "sub": "Утром, 10 минут", "value": "Сделано", "progress": 1 }
  ],
  "say": "Сегодня сделано 2 из 3 привычек. Воды выпито 5 из 8 стаканов."
}
```

The whole app is in `docs` «examples»: `habits` (habits with progress, the week in bars beside the week before,
reminders with switches).

## When to move to a window

- a year of days as a coloured grid, a chart of the body, a mood picked by drawing;
- dragging habits into another order;
- a workout timer with sound and motion every second.

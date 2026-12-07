# Recipe: study («Учёба»)

## When it fits

A person learns: a language, an exam, a course, the theory of an instrument. They open the card before a session,
for a minute, once a day. It answers: what to study today, how far I am, and whether it is getting better.

It is another recipe when a guide leads the practice lesson by lesson (`teacher`), or when the person only counts
the time spent (`tracker`).

## Parts

| The question | Parts |
|---|---|
| What is due today | `big` («12 карточек») with `cap`, `rows` with `mark` |
| How far in each topic | `items` with `progress` and a button «Повторить» |
| Whether it is getting better | `series` of kind `line`: this month, and the month before dashed |
| How the last test went | `donut`: right, wrong, skipped |
| A quick question in the card | `cap` with `choice`; the tap returns the next question or the result |

## On a desk

What is due today first, the progress chart next, the topics last. A quiz inside a card asks one question at a time:
each tap returns the next card, and `progress` shows how far the quiz is.

## The look

- Study cards are read closely: calm colours, room around the words, no moving scene.
- Right and wrong come with words and marks, not with green and red alone.
- The language being learned keeps its own script and spelling. Everything else is in the home's language.

## Example card

As a Russian home gets it:

```json
{
  "cap": "Как по-английски «яблоко»?",
  "choice": {
    "options": [{ "id": "apple", "text": "apple" }, { "id": "pear", "text": "pear" }, { "id": "plum", "text": "plum" }],
    "selected": null,
    "tap": "answer"
  },
  "progress": { "value": 0.4, "text": "Вопрос 4 из 10" },
  "say": "Вопрос 4 из 10. Как по-английски яблоко?"
}
```

## When to move to a window

- cards that flip, letters drawn by hand, a map to point at;
- listening and speaking (sound);
- a typing drill against a clock that ticks faster than once a second.

Lessons led step by step with practice are the `teacher` recipe.

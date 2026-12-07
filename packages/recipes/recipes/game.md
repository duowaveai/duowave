# Recipe: game («Игра»)

## When it fits

Play: a quick game on the desk, a riddle of the day, a voice game on the speaker, a quiz for the family. People come
for fun and stay for minutes. Most games are a window or a voice game. A card holds the scores, or a game played one
tap a turn.

## Which shape

- **A window** (`panel.js`) for motion in real time, own drawing, keys and swipes, sound. Example: `docs` «game»
  (all of «Неоновая змейка»): a desk tile with its own frame where something already moves, and the game in a
  section behind «Играть».
- **A voice game** for turns said aloud with the «Время вышло!» timer: `docs` «examples» → `quiz`. A talk that the
  model leads: `games`.
- **A card** for a game of one tap a turn with nothing moving between turns, and for the scoreboard.

## Parts of a card

| The question | Parts |
|---|---|
| My best and my last games | `big` with `cap`, `rows` |
| How my scores go | `series` of kind `bars` |
| A riddle with answers to pick | `cap` with `choice`; the tap returns the result |
| When the next riddle comes | `rings` |

## The look

- A game owns its world. A window's look is all its own (the background, the text, the buttons and the text on
  them), so the game reads the same in light and dark.
- The look comes from the game's own subject and the person's words, with one signature effect.
- A win gets one designed moment. The sound has a button «Без звука». Under «меньше движения» the game still plays,
  with less travel and no shaking.

## Example card

A riddle of the day, as a Russian home gets it:

```json
{
  "cap": "Загадка дня: что можно увидеть с закрытыми глазами?",
  "choice": {
    "options": [
      { "id": "dream", "text": "Сон" }, { "id": "dark", "text": "Темноту" }, { "id": "nothing", "text": "Ничего" }
    ],
    "selected": null,
    "tap": "answer"
  },
  "rings": [{ "label": "до новой загадки", "endsAt": "2026-12-08T06:00:00Z" }],
  "say": "Загадка дня: что можно увидеть с закрытыми глазами? Сон, темноту или ничего?"
}
```

## When to move to a window

Almost every real game: anything that moves on its own, own drawing, keys, swipes, sound. The card stays for the
scores and for games of one tap a turn.

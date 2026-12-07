# Recipe: teacher («Учитель»)

## When it fits

A guide teaches through practice: an instrument with a MIDI keyboard, a language by voice, a craft in steps. The
person comes for a lesson of ten to thirty minutes, a few days a week. The card answers: which lesson is next, how
the last one went, and how long I have kept it up. The lesson itself happens in a window or by voice.

It is another recipe when the person reviews material on their own (`study`).

## Which shape

- **The lesson in a window** when it needs keys, sound, drawing or motion: `docs` «examples» → `midi` (a keyboard on
  screen and a real one, melodies, progress).
- **The lesson by voice** when it is a talk: the model leads (`model` and `continue`), the timer waits for the
  answer, and the score is kept in `kv`. Examples: `quiz`, `games`.
- **The card** on the desk shows the next lesson, the days in a row and the progress. A window's own tile can stand
  on the desk too, with a button that opens the lesson, as in `docs` «game».

## Parts of the card

| The question | Parts |
|---|---|
| Which lesson is next | `items` with `progress`, and a button «Повторить» on the lessons done |
| How long I have kept it up | `big` («7 дней») with `cap`, `delta` against last week |
| How it goes | `series` of kind `line`: right answers this week, and the week before dashed |

## The look

- Practice wants calm and big targets.
- Right and wrong answer at once (within 150 ms of a key) and with words and marks, not with colour alone.
- The teacher praises one real thing and names one thing to fix, not ten.
- The progress is saved with one call at the end of a lesson, never on every key.

## Example card

As a Russian home gets it:

```json
{
  "big": "7 дней",
  "delta": { "text": "+2 к прошлой неделе", "tone": "up" },
  "cap": "занятия подряд",
  "items": [
    { "title": "Урок 7. Аккорды до мажор и ля минор", "sub": "Следующий. Скажите «начни урок»", "progress": 0 },
    { "title": "Урок 6. Левая рука", "sub": "92 % верно", "progress": 1,
      "buttons": [{ "text": "Повторить", "tap": "repeat", "with": { "lesson": 6 } }] }
  ],
  "say": "Вы занимаетесь 7 дней подряд. Следующий урок седьмой: аккорды до мажор и ля минор."
}
```

## When to move to a window

The lesson itself, when it needs a keyboard on screen, sound, notes that move, drawing or a camera. The card stays
for what comes next and how it goes.

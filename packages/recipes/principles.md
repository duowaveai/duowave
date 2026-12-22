# Principles: how widgets, desks and windows look and work

Every builder at the bench reads this: the Workshop's own builder, the built-in «Агент» and any connected work system.
It holds principles, not looks to choose from. A thing's look starts from its task and from the home it goes to. The
recipes (`docs` «recipes/<id>») and the examples (`docs` «examples») show the principles at work. The parts of a
card are in `docs` «cards».

The words on a card come out in the home's language. The examples here are in Russian, as a Russian home gets them.

## 1. Start from the task

Answer three questions before choosing a colour:

- **What does the person look at?** One number, one list or one picture. It goes first and biggest.
- **How often?** A glance in passing (a wall tablet, many times a day), a daily check (a minute in the morning) or a
  working session (an hour at the computer). A glance needs one answer and almost nothing to read.
- **Which decision does it help?** Order more beans, approve a refund, water the plant, start the lesson. When no
  decision comes to mind, the request may want an answer in words, not a widget.

Then:

- One card answers one question. «Выручка сегодня» and «Ждёт вашего «да»» are two cards.
- What helps the decision goes under the answer, smaller. What is needed rarely goes into a window or a phrase.
- Build with data that looks real: plausible values with units, real labels, and one state worth seeing, such as an
  empty list, a late order or a fall.
- A working card (money, orders, tasks) is a tool. Precision and calm come first, and its character lives in small
  details. A home card (the family, a countdown, the evening) may carry more feeling. A game is a world of its own.
- The desk holds a card in one of four sizes: small (a square of 168 points), wide (352 by 168), tall (168 by 352) and
  large (352 square). The person picks it in «Примерка» and in the widget's «⋯». Small shows the head and the first
  part, wide the head and two parts side by side, tall the head and a list, large all of it (`docs` «cards», «What a
  card shows at each size»). So the answer goes first: the small square still answers the question.

Example: «сделай виджет выручки» for a café owner who looks between orders gives a big «18 420 ₽», the pill «+6 %»,
the caption «к тому же дню прошлой недели» and a thin line of the last eight days. No table, no axes, no picture.

## 2. Then the home

The Workshop puts these in the instructions:

- **The theme:** glass or flat, and three colours for each mode (background, text, accent).
- **The neighbours:** the titles of the widgets on the target desk, and which of them wear their own look.
- **The recipe**, when one was picked. Read it first.

How to use them:

- Light or dark belongs to the device, not to the home. The same card shows light on a phone at noon and dark on the
  wall tablet at night. Design for both modes, and look at both in «Примерка».
- Join the neighbours. Every widget on the desk stands in the same frame and material, so a card stands out by what
  it says: one big number, one clear list. Four cards that all shout tire the eye.
- The person's own words win. «строго», «ярко», «как газета»: do what they said, even where these principles would
  choose otherwise.
- With no theme in the instructions, make the card in the theme's own colours: the panel gives them.

## 3. One look, by meaning

- A card without `look` follows the theme: its background, its text, its accent. This is how a card stands on the
  desk, in the desk's own frame.
- On the desk the colour comes from meaning. A card's `look` shows there only as a sky (`look.scene`, the skies in
  `docs` «cards»), drawn still in the panel's own sky colours by day or night, or as a picture of the content (a
  cover, a photo, a poster, a map) under a veil so the text reads. Give a card a sky or a picture only when it tells
  something: rain behind a forecast of rain, the cover of the record that plays.
- `look.colors` and the decorative scenes are drawn only on a card in a chat. The Workshop's check refuses them on a
  desk card.
- «Сделай красивее», «сделай в теме», «другой вид»: change the layout, the words or the picture, never the data or the
  logic. «В теме» means no `look` at all.
- A window gets one look, and the person can ask for «Другой вид».

## 4. Decoration earns its place

Decoration is whatever is not data, a label or a control: a scene, a gradient, a photo, a glow, an icon. Keep it
only when it does one of two jobs.

- **It helps reading.** Rain falls behind a forecast of rain. The photo of the dish sits on its recipe. The card
  turns red when the beans run out.
- **It sets a mood that the task asks for.** A calm night sky behind the bedtime story. A festive card that counts
  down to a birthday.

Cut the rest. Decoration that does neither job: a gradient behind a table of numbers, glass and blur for their own
sake, a thick coloured stripe on the left of every row, gradient text, emoji in place of icons on a working card, a
progress ring with no progress behind it.

- Spend boldness in one place: one strong move a card, and everything around it quiet.
- Structure says something true. Numbers 1, 2, 3 only for real steps, a badge only for a real state, a line only
  between different things.
- Before you finish, take one thing off.

## 5. Readable in both modes

- Text needs a contrast of 4.5:1 against what is behind it. Big text (24 px, or 19 px bold) and the marks that carry
  meaning (chart lines, bars, control borders, the focus ring) need 3:1.
- In tones, where 0 is black and 100 is white (the scale of Material Color Utilities), two colours 40 tones apart
  give at least 3:1, and about 50 tones apart give about 4.5:1. Check the real ratio. «Проверить» does it for a look.
- A painted card has one ink: light text on deep colours by default, `ink: "dark"` on light ones. Keep the look's
  colours close in brightness. A gradient from deep navy to pale cream breaks at one end.
- Secondary text on a colour is a shade of that colour, never plain grey.
- Colour never carries a meaning alone. A fall is red, and it also has «▼» and a minus. A late task has a mark and a
  word. People who do not see colour, and the voice, get the same meaning.
- A window takes either all its colours from the theme's tokens (`var(--text)`, `var(--bg)`, `var(--accent)` and the
  rest), so it changes with the theme, or all its own: background, text, buttons and the text on the buttons. A mix
  of the two breaks in one of the modes.

## 6. Numbers and charts

- A number comes with its unit: «18 420 ₽», «5 из 8», «26 ч». Keep the number and its unit together with a no-break
  space. Group the digits the home's way. Round to what the decision needs: «18,4 тыс. ₽» on a tile, the exact sum
  on a receipt.
- A change needs a base: «+6 % к тому же дню прошлой недели», not «+6 %» alone. «Compared to what?» is the first
  question of any chart.
- `tone` is a meaning: `up` is good, `down` is bad, `flat` is neutral. Good is not always up: two fewer open tickets
  is `up` with the text «−2».
- A card names no colours. The panel colours the series from the theme, series 1 in the accent's family. A meaning
  goes through `tone`, never through a hex code.
- Pick the chart by the question:
  - how a value moves over time: a line (`series` of kind `line`, or a small `line` under a number);
  - a few periods or groups side by side: bars;
  - the parts of a whole over time: stacked bars;
  - the parts of a whole now: a `donut` or `shares`, up to six parts; more parts read better as rows by size;
  - the same question for another period or cut: a tab (Неделя, Месяц, Каналы), not one more chart.
- The previous period goes dashed in the same colour (`previous`). The eye compares the shapes, not two colours.
- A small line under a number needs no axes. It is a picture the size of a word.
- Each mark shows data: no 3D, no shadows on bars, no grid for its own sake. A legend appears only for two series
  or more. Set `unit`, so the value under the finger reads «18 420 ₽».
- Bars start at zero. A cut bar lies about size.
- Past four series a chart turns into noise. Use tabs, several cards of the same scale side by side, or a window.

## 7. Lists and actions

- One row is one thing. The words that tell rows apart come first, and the value comes last. Time goes in as ISO,
  and the panel writes «14:05» for today and «12 нояб.» for other days.
- Sort by the decision: the oldest request first in «Ждёт вашего «да»», the nearest deadline first in tasks, the
  biggest share first.
- A button says what it does: «Одобрить», «Вернуть деньги», «Полить». Not «ОК», «Да» or «Продолжить». The result
  repeats the verb: «Одобрить» gives «Одобрено».
- A row has two actions at most. The main one is filled (`tone: "main"`), the risky one is red (`tone: "danger"`),
  and its words say the risk too.
- What cannot be undone asks first, or can be taken back. After «Отклонить» the row shows «Отклонено» and «Вернуть»
  for as long as the source allows it.
- A switch (`toggle`) is for what stays on, like a rule or a reminder. A button is for one act.
- Every tap answers with the new state: the function returns the new card. The person never wonders whether it
  worked.
- An empty card says what comes next: «Ничего не ждёт вашего «да»», «Скажите: добавь молоко». Never a blank card.
- An error says what happened and what happens next: «Касса не ответила. Попробую снова через 5 минут». Not
  «Ошибка 500».
- Plan for the extremes: a name of 40 letters, a translation a third longer, one item, a thousand items. The kit
  keeps limits (50 rows, 10 items, 20 feed entries): show the first few and say how many more there are.
- In a window, every control is at least 24 by 24 px (44 on a phone), with space between controls.

## 8. Words

- Use the person's words, not the system's: «касса», not «POS API». People see «приложение», «виджет», «навык»,
  never «плагин» or «пакет».
- Write full sentences with a verb, one thought each. In Russian, no «X — Y» in place of a verb, no «;», no slogans
  and no software metaphors such as «живёт» or «уши».
- A label labels and a hint helps. One element does one job.
- Dates, numbers and money go in the home's language and format: `host.i18n` in `backend.js`, `Intl` with
  `useLocale()` in a window.

## 9. Motion

- A card never moves by itself. The panel moves a look's scene, and stops it off screen and under «меньше
  движения». Choose a moving scene only when its motion helps the task. Motion pulls the eye, and a desk of moving
  cards wears it out.
- `refreshS` follows the data: exchange rates hourly (3600), weather every 15 minutes (900), a queue every 10 to 30
  seconds. Never more often than every 10 seconds.
- In a window, motion explains a change or confirms a tap:
  - a tap answers within 100–150 ms, a change of state takes 150–300 ms, a new view 300–500 ms;
  - things ease out and do not bounce by habit, and they leave faster than they arrive;
  - one designed moment at most, such as a win in a game;
  - animate transform and opacity, and stop the loop when the window is hidden;
  - under `prefers-reduced-motion`, keep the change of state and drop the travel;
  - what moves by itself for more than 5 seconds next to other content gets a pause, and nothing flashes more than
    three times a second.
- Numbers that change keep their width, so the card does not jump. The panel does it on cards. In a window, use
  `font-variant-numeric: tabular-nums`.

## 10. The voice

The speaker says each card aloud, and the model answers questions from it.

- `say` answers the card's question in one or two short sentences: «Выручка сегодня 18420 рублей, на 6 процентов
  больше, чем в тот же день прошлой недели».
- Units and signs go as words: «рублей», «процентов», «меньше на 2». «▼», «₽» and colours mean nothing aloud.
- Lead with the answer, then the one thing to act on: «Ждут вашего «да» 3 просьбы. Первая в очереди: вернуть гостю
  деньги за заказ 418».
- Name three things at most, then «и ещё 4».
- Without `say` the gateway reads the card's title, number, caption and first rows, the last value of each series
  and the shares of a donut. What a chart means, such as the rise against last week, only the card's own `say` can
  tell.

## 11. Windows

- Make a window when a card cannot do the job: own drawing, input finer than a field and buttons, motion more than
  once a second, sound, or a part the kit lacks. Tell the person why: «В карточке нет детали для воронки, сделаю
  окошко».
- Draw with the kit's components what they can draw: `Parts` for a whole card, `Series`, `Donut`, `Rows` and `Feed`
  for one part, with taps through `onTap`. They take the theme's colours, so the window matches the desk. Write your
  own HTML and CSS only for the rest.
- The look gives a window its type, palette, density and one signature detail. The controls stay standard: a button
  looks like a button, a tab like a tab.
- The floor of a window: the keys work and the focus shows; every control has a name; no action needs a gesture
  alone, so a drag has a tap instead; a field's text is 16 px or more on a phone; long text wraps or ends in «…»; the
  window fits 320 px without scrolling sideways; loading, empty and error states are drawn.

## 12. Before you finish

1. Can the person answer the card's question within three seconds?
2. Does it read in every size it takes, light and dark, in «Примерка»?
3. Empty, one item, many, a very long name, an error: does each state look right?
4. Does every tap answer with the new state?
5. Does `say` answer the question aloud?
6. What can you take off?

## Where these ideas come from

They are retold in our own words, and no text is copied. The credits are in `THIRD_PARTY.md`.

- Anthropic's `frontend-design` skill (Apache-2.0): start from the subject's own world, spend boldness in one place,
  treat words as part of the design.
- impeccable (Apache-2.0): a working screen shows its craft as precision and restraint, colour has roles and
  meanings, every state is designed, and a floor of quality holds under any look.
- Vercel's Web Interface Guidelines (MIT): visible focus, keys for everything, no action by gesture alone, digits of
  one width, motion on transform and opacity, honest loading and empty states.
- WCAG 2.2 (W3C Document License): the contrast ratios, colour never alone, targets of 24 px, focus that stays in
  view, a way to pause motion.
- Material Color Utilities (Apache-2.0): tonal palettes, and the distance in tone as a measure of contrast. The panel
  uses this library to make the series palette.
- General ideas from the study of charts and of usability: every mark shows data, a chart as small as a word, compare
  with something, show what the system is doing, let people undo, speak their language.

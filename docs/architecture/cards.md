# The rules of a card

A card is data: a few parts of one language, which the hub checks and the panel draws with its own kit. No card is
drawn for a scenario. A source (an app, a skill, Thinking, an agent, an MCP server) chooses what a card says and which
parts it is made of. These rules say which parts exist, how each is drawn in each place, and what only the hub sets.

The owner set the rule on 10.12.2026 and approved these rules and their drawing on the same day. The plan that builds
them is plans/landing-chat-tasks.md («The rules of a card»). The drawing is the
pictures `40`–`60` of `reports/landing-chat-tasks-screens/` beside the repository, made with the panel's own parts.

What is not built yet is marked «planned» with its stage of that plan.

## What is free, and what is fixed

- **Free:** what a card says, and which parts it is made of. Its source chooses.
- **Fixed by these rules:** which parts exist, their fields and limits, and how each part is drawn in each place.
- **Fixed by the hub alone:** what a person trusts or decides by.

| What only the hub sets | Why |
|---|---|
| A question's head «{кто} хочет …», its buttons and their words, the facts under «Подробнее» | An agent could draw «Разрешить» that does something else, or hide the real call |
| Paying: the sum, the currency, what it is paid from, the limits, «Оплачено» only after the hub saw it paid | Money. See plans/agent-payments.md |
| The line under an answer: who thought, where, when, how a phrase came in, whose a card is | An agent cannot say «дома» of itself, or pass a server's card off as the character's |
| The outcome's first word | «Разрешено» must mean that the person said yes |
| A work's state: goes, waits, done, failed, «Стоп» | A person must see a work and be able to stop it |
| «⋯» and what it opens | The steps of an answer are the hub's record, not a source's story |
| Colours, type, sizes, motion | One look for every source. A source names a tone, never a colour |

## The sources and their doors

| Source | Its door | Built |
|---|---|---|
| An app | its function returns a card of parts (`bus/cards.rs`) | yes |
| A built-in skill | `Outcome.card`, parts. The computer's timers have a card of parts the hub makes for «Сейчас» (`timer_card` in `client/mod.rs`) | yes: the timers' card in «Сейчас», `Outcome.card` (weather, timers, alarms, reminders) and the timer in the chat. An alarm's card is `big` and `cap`, its list `rows`: `clocks` is a city's time now, not an alarm |
| The quick model | `show_card` under its answer: format 1 with pictures and buttons, or the parts (`mcp/thinking_card.rs`) | yes |
| The hub, out of an answer's own words | the check of a card nobody showed (`talk/card_check.rs`, below) | yes, on the branch `chat-flow` |
| An agent | `show_card` on its work: format 1 (`mcp/agent_cards.rs`), and the kit's parts themselves (format 2) | yes, formats 1 and 2 |
| A tool whose server knows the language | a card in the result's `_meta`, under the key `app.duowave/card` | yes |
| A tool whose server does not know it | a model reads the result and fills a card, or the server's own window (MCP Apps) | yes |
| The hub's own widgets, for a phone that draws the desk itself | the parts, made from what the panel's widgets show (`client/desk_own.rs`; the phones' contract is `docs/plans/phone-cards/README.md`) | yes: timers, music, tasks, questions, what is not supported yet, memory, character, mode |
| The hub | its frame: the line under an answer, a work's row, the question, the outcome, «⋯» | yes. The model's reasoning under «Шаги ответа» is drawn when given, and the hub does not give it yet |

- **One check for every door:** the parts and their limits, pictures by `https` or from the home's folders and taken
  into the hub, links that open outside. A refused card is answered with the field that failed.
- **A thing with a link and no picture** of an agent's card gets the picture its page names for itself (`og:image`,
  `twitter:image`), as a messenger's link preview, or else its site's icon as the thing's small `mark`
  (`mcp/link_pictures.rs`, docs/plans/own-agent/result-cards.md, «Pictures and files»).
- **The hub never guesses a card** from data it does not know. It does not build one from a tool's
  `structuredContent`. A server without our format is answered in words or shows its own window.
- **It may lay out the words of an answer** (plans/chat-flow.md, section 2). An answer came as
  a list, a table or a few numbers, and nothing was shown with it: the words go to the person at once, then the hub asks
  once for a card. An agent is asked itself, quietly, in the same talk. For a quick answer, and for an agent that has none
  of DuoWave's tools, the quick model puts the answer's own words into the format. A thing the answer does not name or a
  number it does not have throws the card away. No card came: the words stay. Written down as `card.check`.
- **The switch** is the skill `duowave-cards` in «Виды ответов». Off: a card only when the person asks for one.
- **One card an answer.** A model's own `show_card` takes the place of a tool's card.
- **An agent learns the language** from the agents' skill `duowave-cards` (`skills/duowave-cards/SKILL.md`, on the
  format 1 by examples, format 2 and `sheet`) and from `show_card`'s description, which names the parts with a word
  each from `PARTS`.

## The language

The parts are the kit's. `PARTS` in `crates/duowave-apps/src/bus/cards.rs` says what each is for, and its checks hold
every limit (how many rows, points, things, how long a title). This document does not copy the limits: the code is
their one place.

| Family | Parts | What for |
|---|---|---|
| A number | `big`, `cap`, `delta`, `tiles` | a big number or word, its caption, a change with its meaning, short values side by side |
| Over time | `line`, `bars`, `series` | the course of a value, bars by day or person, several lines and the previous period |
| Shares | `shares`, `donut` | shares as a bar, shares in a ring with a total in the middle |
| Time | `clocks`, `rings` | the time in other cities, a countdown to `endsAt` that runs by itself |
| Lists | `rows`, `items`, `feed`, `table` | rows of text and value with up to two actions, things with a picture (or the site's mark), link and button (one of them `picked`), who said what, a table to compare with one row picked |
| Things | `picture`, `file`, `model3d` | a picture from the home's folders or `https`, a file to open or keep, a 3D model |
| Acts | `progress`, `choice`, `buttons`, `toggle`, `input` | how much is done, pick one, replies or links, on and off, a short answer |
| For the ear | `say` | the card's words for the voice, a station and the search |
| For the desk | `look` | the widget's colours, picture and scene. Drawn on the desk only |

- **A tone is a meaning,** never a colour: `up` good, `down` bad, `flat` neutral. The colours are the theme's.
- **A version.** A card may say `v`, and none means 1, today's kit. A part never changes its meaning. A new field is
  optional. A part is not taken away while a source can still send it. Format 1 of the agents stays as a way in.
- **What a source does not send:** colours (a tone only), type, sizes, places on the screen, code, its own HTML. Its
  own HTML is a window (MCP Apps), not a card.
- **A card's buttons are replies or links.** They never say «Разрешить», «Оплатить» or «Отклонить», in any language
  of the home. Agreeing to a step that matters is asked by the hub alone, in its question.
- **A button of a card under a quick answer is the person's next phrase:** its tap is `say`, `with.text` is what stands
  on it, for an item with the item's title. The panel sends it as if it were typed. What an open question would hear as
  its answer («Да», «Второй», «Продолжай») is refused, so a press never lets an action through.
- **What may be fetched for a quick card:** a picture or a page whose address a tool of the same turn gave, or a piece a
  tool gave (`talk/given.rs`, `of_card`). An address the model made up could carry the home's words out.

## The places

| Place | Size | `look` | A part not drawn here |
|---|---|---|---|
| The desk | the widget's | drawn | none: every part is drawn |
| Inside an answer | inline (below) | not drawn | the whole card goes under the answer |
| Under an answer | the answer's width | not drawn | its words |
| An agent's card at its work | under the answer, at its width; a small one (the inline rule) inside the answer as an inline card (plans/chat-look.md, D1) | not drawn | its words |
| A question's peek | inline, and `items` too: at most 2 things, the picked one first, then «и ещё N» | not drawn | its words; a `table` says its picked row, else its first two rows |
| A narrow window, a phone | the row's width | as in its place | as in its place |
| A card kept as a result, opened | the width of its place | not drawn | none: every part is drawn |
| Its small view: a chip in an answer, a shelf, the gallery | the same drawing, scaled by its width | not drawn | none |
| The voice, a station, the search | words: the card's `say`, or words made from its parts | none | none |

- **Each part has a line for each place:** how it is drawn there, or that its words stand. A part is never left out
  silently. The table lives in the panel, `panel/src/cards/places.ts`.
- **In the chat a card always follows the theme.** Its own colours and backdrop (`look`) are drawn on the desk only.
- **A narrow card** puts a thing's value and button under its title, so the title keeps its width.

### Inside an answer

Only short cards go inside the answer's bubble. If any one part is not in this table, the whole card stands under
the answer at the answer's width.

| Parts | Inline |
|---|---|
| `big` with `delta` and `line` | one row: the number, the change in its tone, a small line at the right |
| `big` with `cap` and `tiles` | the number and its caption, then up to three tiles in a row |
| `rings` | one row a ring: the ring, the time left, the label. Three at most |
| `clocks` | one row a clock, two at most |
| `rows` | up to three rows |
| `progress` | a bar with its words |

One inline card an answer. A card over 2 KB is not inline. The countdown ring is green (`--k-own`), in every place.

## The hub's frame

### The line under an answer

| Who thought | Dot | Words |
|---|---|---|
| a home model | `--k-own` | «Qwen · дома · 08:13» |
| a skill or an app | `--k-own` | «Таймер · дома · 08:14» |
| a cloud model | `--k-out` | «Claude · облако · 08:13» |
| Yandex | `--k-out` | «Яндекс · 08:13» |
| an agent | `--k-agent` | «Агент · своя машина · 08:21» for the box on the Mac, «Агент · Турбо · 08:21» for a box on a Турбо, «Простой агент · хаб · 08:21» for the agent in the hub, the agent's name for one linked by address |
| unknown (old lines) | none | «08:13» |

The hub takes these words from the request's steps and the work's agent, never from the source.

A correction stands right under its answer, marked «Поправка» by the hub: the face's sentence that takes back a
claim no tool call backs (on the branch `stage`). It has no line of its own: the answer's line stands under it.

### How a phrase came in

A person's phrase carries a mark the hub sets from where it came: «сказано вслух · Кухня», «с телефона», «из
Telegram». A phrase typed on this computer has no mark.

### Whose a card is

- A card from an app or a server carries the line «из «Кино»», written by the hub. An app's card adds «Открыть», and
  «Поставить на стол» when the app is not on the desk.
- An agent's card stands inside its work's card, under its head, which names the agent. «Поставить на стол» of the
  card is in the work's «⋯»; the card itself carries no button. A work that made a thing of the workshop has no such
  item: the thing goes on the desk by the hub's answer, so there is one «Поставить на стол».
- The character's own cards (a skill's, Thinking's) carry no such line.

### A task's row

An agent's work is a run of a task, and the chat shows the task, not the run
(plans/task-threads.md, section 3; `TaskInChat` in `panel/src/screens/task-row.tsx`).

- **One row for a task,** on the last line of the chat that says a run of it began (`threads::row_line`). It changes in
  place: the ring of its state, its name, one line, how many messages its talk has. A press opens the talk.
- **What else of the task stands in the chat:** its question, with the buttons of the question below, and its end with
  the agent's card and the chips of what the task made. Words said inside the task stay in its talk.
- **«⋯» of the row's line** has the answer's items. Renaming, moving and deleting are inside the task.

- **A screen run has its path instead of the row** (plans/screen-path.md; `RunPathCard` in
  `panel/src/screens/run-path.tsx`): the plan as stages, what happens now, the steps of each stage. It stands on the
  first line that tells of the run, in a chat, a project and the task's own talk, and stays there when the run ended and
  the event log has forgotten it (`crates/duowave-brain/src/talk/path.rs`). The phones draw the same `path`.

A line with no row (the task was moved to another chat, or a hub before the tasks) draws the work's card, as follows.

### A work's card

A work has one card in the chat, whatever it does (the stage's hand check of 11.12, finding 8; `panel/src/chat/work.ts`).
It stands inside its line's bubble, on the chip.

- **The head is always the row:** the agent's dot, the title, the hub's step (or the work's state with its mark), the
  verbs the hub sends for the work, and «⋯». The verbs are the card's buttons in the hub's order and words: «Остановить»,
  or under a fresh hand-over «Ответить быстро» and «Отменить», and «Открыть в …» when there is one. A `panel` tap
  («Весь ответ») is not drawn: «⋯» opens the work. The panel adds no verb and picks no look by a button's name.
- **Under the head only what the work has:** the words of its end that the line has not said already, the agent's
  card, the workshop's thing alive, the question with the hub's answers, the fields of keys, «Поставить снова» for a
  thing taken off the desk («Поставить на стол», «Включить» for one only tried or kept). A text that only repeats the line is not drawn: a stopped work says «Остановлено» once,
  in its head.
- **States:** it goes, waits in the queue, waits for the person («Ждёт вас»), is on pause («На паузе · 1 из 3», with
  «Продолжить»), done («Готово»), not finished («Не доделано»), failed («Не получилось»), stopped («Остановлено»). How a
  person ended it, when the hub sends `end`, says more: on the desk, on the try-on, put off, declined, removed.
- **«Ответить быстро»** gives the phrase back to the face: the work ends `stopped` with `end: "handback"`, and its
  head says «Быстрый ответ» with no mark — the question goes on being answered, nothing says it stopped (finding 15).
  «Отменить» stays «Остановлено».
- **An earlier line of the work** is the same head alone, marked by what the work was then: handed over, done, failed,
  stopped, a thing's former look, or no work any more. No verbs, no «⋯», no tick drawn always.

### The question

- The head starts with the hub's «ДиВи хочет» or «Агент хочет», then the agent's words.
- The peek is the agent's card at the inline size. When the agent sent nothing, the hub builds the question from its
  own data («Агент хочет воспользоваться «Кино»: Оплатить билеты» — the app's or server's title and the tool's title for
  people, never its description; no title — «… воспользоваться «Кино»»; the call's arguments as rows, a field's title and
  value or the value alone) and adds nothing.
- The answers are the hub's card of the work, as sent (`question_parts` with `later_of`): its buttons in its order and
  words, a choice's own options, a field for words. A gate has «Разрешить» and «Отклонить», and «Не сейчас» only when
  the hub says it can wait. Every place draws them so, with one part (`panel/src/cards/answers.tsx`): the chat,
  «Сейчас», a work's page in «Работы», the projects board; the desk and the strip over the dock show the same buttons.
  A place may add its own way to answer after them (by voice), never rename, drop or add an answer.
- Each kind of question says its answers in one place, with the kind (`asked::Kind::answers`): its own answers in
  order, where the question's offers go, and while the work takes a tap. A kind only a phrase answers says so, and its
  card says «На этот вопрос отвечают голосом.». The match has no arm for «the rest», so a new kind does not build
  without its answers. The card adds the general rules: a choice or words when the question expects them, a dangerous
  yes and no named «Разрешить» and «Не разрешать» (the yes the panel's alone), and a gate's «Не сейчас» when there
  is room.
- «Сейчас» (`/api/v1/client/now`) gives each person the works they have a claim on (`TalkLayer::claims`): an admin
  all of them, a project's leader its works, else who began it. A work that is anyone's needs the right to use the
  apps. Taps reach only those works. Its section is by whether the work is over (`Work::ended`), never by a list of
  states: «Идёт» holds one on pause too, «Готово» only what ended.
- «Подробнее» holds only what the hub knows: the server, the action, the call's data. «Всегда можно» is there, so it
  is not pressed by chance.

### The outcome

After the answer the buttons give way to a capsule. Its first word is the hub's, the text after «·» is the agent's.

| What happened | First word |
|---|---|
| a yes to an agent's question | «Разрешено» |
| a yes, and the step the hub ran returned | «Сделано» |
| a yes, and the step failed | «Не вышло» |
| a no | «Отклонено» |
| the wait ran out | «Ответа не было» |

«Оплачено» comes with the plan of payments, and only after the hub saw the payment itself.

## The details behind «⋯»

At rest the chat shows the answer, its card and the line under it, nothing more. The details are hidden and open
when needed. They lead where they lead today: a work's page, its steps and its journal.

- **Where «⋯» stands:** at the end of the line under an answer, in a card's «из «…»» line, at the end of a work's
  head when nothing stands under it, and at the bottom right of a work's card when something does (the owner, 11.12).
  The hub puts it on every answer, card and work. A source cannot set or remove it.
- **No «Весь ответ» in the chat.** A work's card there does not draw it: «Открыть работу» in its «⋯» opens the same
  page (the owner, 11.12). «Сейчас» and the pill over the windows keep it, as they have no «⋯».
- **How it shows:** on a computer under the mouse. A press on the line under an answer opens the answer's steps too.
  On a phone, with no mouse, a press on that line opens the same items at the bottom of the screen.

| Where | Items |
|---|---|
| an answer | «Шаги ответа», «Все шаги» |
| a card | «Шаги ответа», «Все шаги», «Поставить на стол», «Данные карточки» |
| a work | «Открыть работу», «Шаги», «Журнал»; «Поставить на стол» for an agent's card, «Поправить» for a thing of the workshop, «Остановить» while it goes |

- **«Шаги ответа»** open under the answer: one line a step, who did it, where, how long («Подумала · Claude · облако ·
  1,4 с»), and the total. The model's reasoning, when it gave one, is folded below and marked «со слов модели».
- **«Все шаги»** and a work's **«Шаги»** are the page read from the event log
  ([course.md](course.md)), from the phrase to the end. Steps of one kind in a row fold into one line («31 шаг:
  чтений 18, нажатий 9, правок 4») and open on a press. What a model or an agent said of itself is marked.
- **The steps come from the event log,** never from the agent's words.
- **«Данные карточки»** show exactly what the source sent. Only with «Для разработчиков» on.
- **«Журнал»** of a work, with commands, files and diffs, is shown only to the home's owner, as today.
- The page once called «Что было» (`panel/src/screens/work-course.tsx`) is called «Шаги» (the owner, 10.12).

## How the language grows

- **A part is named by its shape,** never by a scenario: `rings`, not «таймер»; `items`, not «фильмы».
- **A thing the language lacks** is a window (MCP Apps) or a new part for everyone.
- **A new part comes in one change:** its check and its line in `PARTS`, its drawing in every place or its words where
  it is not drawn, its example on the kit's page, its line here, its tests.
- **What sources ask for and do not find** is written as the event `kit.missing`. The parts asked for most join the
  kit.

## Where it lives

| What | Where |
|---|---|
| The parts, their check and limits, `PARTS` | `crates/duowave-apps/src/bus/cards.rs` |
| Agents' format 1, turned into parts | `crates/duowave-apps/src/mcp/agent_cards.rs` |
| The picture a thing's page names | `crates/duowave-apps/src/mcp/link_pictures.rs` |
| Servers' own windows | `crates/duowave-apps/src/mcp/mcp_views.rs` |
| The panel's drawing of the parts | `panel/src/cards/parts.tsx` |
| The desk's `look` and scenes | `panel/src/cards/look.tsx` |
| The table of places | `panel/src/cards/places.ts` |
| Results: what a card is kept as, its small view and its opening | `crates/duowave-brain/src/talk/results.rs`, `panel/src/results/{small,view,parts}.tsx` |
| The card's key in an MCP result | `_meta["app.duowave/card"]` |
| What an app's author reads: a card or a window | `docs/plugins/cards.md` |
| What the home's agents read | `skills/duowave-cards/SKILL.md` (on the branch `stage`) |

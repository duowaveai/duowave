# Разговор: без колонки и слой разговора

Часть описания устройства DuoWave — [ARCHITECTURE.md](../ARCHITECTURE.md). Пути `src/…` — от `gateway/`.

## Разговор без колонки (`src/talk/`, план)

Голос входит в шлюз двумя дорогами. Колонка сама ловит своё слово и шлёт звук по `/uni.ws` — разбор фразы, навыки и
ответ живут в её сессии ([голосовой тракт](voice-path.md)). Вторая дорога колонки не требует: пульт пишет фразу микрофоном компьютера, шлюз
распознаёт её своим «Слухом» (`POST /api/v1/listen`), и слой `talk/` отдаёт её «Мозгу» — после правил слоя разговора
(ниже: «Слой разговора»).

- **«Как говорить»** (`talk/input.rs`). Настройка `voice_input` — `{input: station | computer, before}`; у каждого
  шлюза своя (`LOCAL_SETTINGS`), у шлюза на самой колонке её нет. `computer` запоминает режим в `before`, ставит
  «Своё» и запирает его: `ModeService::switch` отвечает 409 на `relay` и `gateway`, кто бы ни просил — пульт,
  отладочный API, аварийные слова колонки. `station` снимает замок и возвращает режим из `before` (нет дороги —
  «Вместе»). При старте `computer` держит «Своё». `/health` говорит `voiceInput`.
- **Фраза** (`talk/mod.rs`, `POST /api/v1/talk {text, via, heard, voice, fresh}`, право `use:chat`). «Мозг» —
  `DialogService::answer` с историей `panel:<человек>` (та же, что у чата «Спросить мозг»), быстрым профилем и
  каналом `computer`; время — по часам компьютера. Ответ — поток событий `start`, `phrase`, `tool`, `done`, `error`
  (или `{said, by}` без `Accept: text/event-stream`); закрытый поток отменяет ответ.
- **Инструменты** (`talk/tools.rs`) — как у разговора колонки, без её команд: справки шлюза идут той же дорогой, что
  у колонки (вызов → `skills.intent_of` → `router.resolve` → `skill.execute`), только Яндекса нет никогда; MCP —
  серверы, открытые голосу (микрофон слышит комнату); инструменты приложений и памяти — от подключений. «Сейчас
  посмотрю.» через секунду, три круга, после текста извне — только то, что ничего не меняет.
- **Журнал.** Каждая фраза — запрос журнала с устройством `computer`, видом `voice` или `text` и режимом `own`; шаги —
  «слух» (где и сколько распознавал пульт: `heard`), «мозг», инструменты, «голос». По ним пульт ведёт орбиту, как у
  колонки. `talk::Origin` хранит, чем открыта реплика: `button`, `answer`, `text`.
- **Подсказка** (`DialogContext.channel`, `dialog/system_prompt.rs`). В канале `computer` нет ни слова о колонке:
  встроенный персонаж собирается из своих регуляторов под именем разговора без колонки — «ДиВи», по-английски
  «Deevi» (`talk/pack/`, пакеты языка), — персонажу из пакета не добавляется строка про слово колонки, правила речи
  говорят про кнопку и шесть секунд после вопроса, отдельная строка — чего на компьютере нет. Свой текст владельца
  не трогается. Подсказка колонки — прежняя слово в слово. Пока выбран микрофон, встроенный персонаж зовётся так и в
  `/api/v1/persona`, и в «Персонажах», и в памяти.
- **Голос фразы** (`POST /api/v1/talk/speech {text}` → `audio/wav`). `OwnSpeech::synthesize_wav`: та же подготовка
  текста, WAV сервера голоса в его частоте; сервер, отвечающий Ogg/Opus, разбирается в PCM 16 кГц. Говорит свой
  выбранный голос (`mixed` — тоже свой); голос Алисы идёт через сессию колонки с Яндексом и здесь молчит — 409
  словами; сервер голоса не поднялся — тоже 409. В режиме `/api/v1/models` не присылает карточку Яндекса.
- **Пульт** (`panel/src/voice-input.ts`, `voice/speak.ts`, `words.ts`). `onComputer()` — одна проверка режима для
  всего пульта. Неузнанная фраза уходит в `talk` в обоих режимах (решение 6 аудиоинтерфейса): в режиме «Микрофон»
  ответ — на полосу вида `answer` и голосом (голос каждой фразы просится, как только она пришла, одна вперёд, и
  звучит по порядку), в режиме «Колонка» — тоже голосом компьютера, если голос дома свой (`computerVoice()`,
  с 0.19.0), а с голосом Алисы — текстом на полосе. Колонка, Алиса и Яндекс спрятаны тем же способом, каким
  прячутся по роли и размещению (`available`, `when`), а надписи общих экранов берутся словами режима (`byMode`).

## Слой разговора (`src/talk/`, план, первый этап)

Общий сервис `TalkLayer` (`talk/layer.rs`), один на шлюз, состояние — по устройству (метка колонки или `computer`).
«Мозг» знает, что делается, а работа принимает слова по ходу. Новых моделей нет: сведения, инструменты, правила.

- **Запись работы** (`talk/works.rs`, таблица `works`, миграция 0012) — одна строка от заявки до итога: вид (`app`) и
  лицо, исполнитель и его имя вещи (`target`: черновик мастерской), название, состояние (`working`, `ready`,
  `unfinished`, `failed`, `stopped`, `interrupted`, `done`), всё желание, заметки вдогонку (с отметкой «прочитано»),
  итог (строка и что стало с вещью), вопрос, откуда реплика (`talk::Origin`), когда итог договорён, токены. Правка
  готовой вещи — новая запись с тем же `target` (`again`). Шедшая при остановке шлюза работа после запуска —
  `interrupted`; сама ничего не перезапускается. Работу находят только по `id`; фокус устройства (вещь в работе или о
  которой говорили последние полчаса) вычисляет одна функция; пределы — в одном месте: две сразу, новая голосом не
  чаще раза в две минуты и не больше десяти в сутки.
- **Исполнитель** (`talk/executor.rs`) — ручки `start`, `add`, `status`, `stop`, `details`, `facts`, `put`, `thing`,
  `open` и сообщения слою: «работаю», «кончил», «решено», «прочёл заметки». Мастерская (`talk/workshop.rs`) — первый:
  следит за карточками черновиков и ходом агента, каждый запуск агента — работа, кто бы его ни начал.
- **Блок «Сейчас»** (`talk/now.rs`) — что идёт, что ждёт ответа, что недавно, что на столе, открыта ли мастерская; до
  230 токенов, режется по токенам, пусто — ничего не происходит. Идёт в меняющуюся часть подсказки рядом со временем
  (`DialogService::attach_now`), агенту мастерской — нет. `GET /api/v1/talk/now` — тот же текст.
- **Инструменты «Мозга»** (`talk/work_tools.rs`, подключение `talk`, право `use:plugins`): `work_start`, `work_add`,
  `work_do`. Ответ — готовая фраза (`ToolContribution.spoken` → `ToolOutcome.spoken`), и отказ тоже: говорится как есть,
  ответ на этом кончается, второго круга модели нет. История разговора хранит не нашу фразу, а строку работы из
  «Сейчас» (`ToolOutcome.kept`, `Outcome.kept`): наша фраза в истории — образец, который модель однажды сказала без
  дела.
- **«Читатель»** (`talk/reader.rs`): фразу в контексте работы — открыта мастерская, ждёт ответа вопрос слоя, работа в
  ходу или о ней говорили последние 10 минут, в фразе слово вещи или название работы — до разговора читает модель
  «Мозга» одним вызовом `read` в действие (`new`, `add`, `status`, `show`, `desk`, `details`, `stop`, `open`, `close`,
  `answer`, `noise`, `talk`). Действие — `Heard` правил: делает и говорит слой; `talk` — обычный разговор. Колонка
  читает перед `command_by_model` и `converse`, пульт — перед «Мозгом».
- **Вдогонку** (`plugins/workshop/activity.rs`, `ToolBox.inbox`): слова идущей работе ложатся заметкой, агент читает
  их на границе круга — после ответов инструментов и перед концом ответа — сообщением «Вдогонку: …»; круги идут
  дальше (+4 круга и 90 с за пачку, не больше вдвое). `Workshop::make` с черновиком при идущем запуске — заметка, не
  отмена.
- **Вещи — по ID.** Работа помнит ID своей вещи (`target`: черновик, пакет). Удаление приходит событием с ID
  (`workshop.changed: deleted`, `packages.changed: removed`), слой сверяет вещь у исполнителя (`Executor::presence`) и
  помечает её работы «в черновиках» или «убрано» (`TalkLayer::recheck`; при старте — `reconcile`). Своей правила слоя
  считают только вещь, о которой есть работа «в деле»: «останови музыку» — слова приложения. В «Сейчас» приложения
  стола — с ID.
- **Очередь** (`TalkLayer::run_queue`): две сразу и новая голосом не чаще раза в две минуты не отказывают — работа
  встаёт в очередь (`queued`) и начинается сама, когда освободится место или пройдут две минуты; десять в сутки —
  отказ. Старт — в одном месте (`TalkLayer::launch`).
- **What is said when something is taken in** (`talk/taken.rs`, since 25.12.2026): one choice of words for every door and
  every kind of work, the screen too, as there is one queue. Words into a going work (`said_taken`): the line of the
  model that sent them there, else one of the pack's — `ack` and `ack_more` for any words, `ack_later` for a question,
  whose answer comes later, `noted` and `noted_later` with the work's name when several go. A work that waits for its turn
  (`said_waiting`): `queued_next`, `queued_in` when it waits for the clock, `screen.queued`. Never the line said last. A
  new door says these lines, never its own; a new language has several ways of each.
- **Правила слоя** (`talk/rules.rs`, слова — пакеты языка `talk/pack/`): как дела, «и ещё…», примерить, на стол,
  подробнее, отменить, дверь мастерской, прежний шаблон «сделай виджет: …». Первыми среди дополнительных правил
  (`ExtraRules::matched_with` — с устройством запроса); открытая дверь (`talk/door.rs`) и ответ на вопрос устройства
  (`talk/asked.rs`) — раньше встроенных правил, управление колонкой не трогают (`ExtraRules::first`).
- **Честное «Готово»** (`talk/ready.rs`): шлюз проверяет черновик после запуска (`Workshop::check`; упёрся в предел —
  `ToolBox.limited`; агент ничего не поменял — `Run.changed`, «ничего не поменялось») — «готово» или «не доделано»;
  строку собирает из названия, манифеста и плана установки. «Поправить … или новую?» и «Сделать свою копию?» —
  вопросы слоя с отложенной просьбой (`asked::Pending`). Говорит
  колонка, с которой начали (`TurnStation::ask`, когда свободна); не договорила — один раз после следующего разговора
  на устройстве. Ответ без активатора читает вопрос устройства: «да» ставит на стол (`talk.desk_by_voice`; опасные
  права — в пульт, `Bus::any_dangerous`; нет ключа — ставит и открывает окно, `open:needs`), «примерить», «нет»,
  «подробнее», «переделай…», «удали». Правка вещи на столе без новых прав встаёт сразу; «верни как было» в 15 минут
  её откатывает.
- **Опасное «да»** (план): одно правило на все места, `core::danger::counts` — вид действия
  (`Danger`), откуда ответ (`Place`) и строки «Кто может разрешать» (`yes.from`). Вопрос дела несёт `id`, кнопка
  называет его (`with.q`). Голосом у компьютера «да» считается, пока вопрос на экране (`POST /api/v1/talk/asks`) и рядом
  ничего не звучит. Самое опасное называют: «да, оплати», слова читает пакет (`work.allow`), живую речь — модель
  (`Kind::Allow`, `thinking/allow.rs`). «Читатель» и общее чтение фразы такое «да» не дают. «Нет» принимается отовсюду.

Порядок разбора фразы колонки: аварийные слова → ответ на вопрос слоя (фраза без активатора) → быстрые правила
(управление колонкой) → открытая дверь мастерской (её команды) → правила слоя → остальные дополнительные правила →
«читатель», если фраза о работе → «Мозг» с блоком «Сейчас» и инструментами работ. У пульта (`POST /api/v1/talk`) —
ответ на вопрос, дверь, правила слоя, «читатель», потом «Мозг».

### Второй этап: договорить и добавить (план)

Пока собрана часть для компьютера (режим «Микрофон»); часть для колонки ждёт вечера проверок.

- **Слова по языкам** (`talk/words.rs`, файлы `gateway/locales/talk/<язык>.json`): что кончает мысль сразу («да»,
  «стоп»), на чём мысль не кончается («и», «чтобы»), что просит подождать («подожди»), что закрывает окно («хватит»).
  Файл выбирает язык дома (настройка «Язык»); новый язык — новый файл и строка в `BUILT_IN`, каркас слов не знает;
  языка без файла — без слов, всё работает как обычная фраза.
- **Конец мысли** (`talk/thought.rs`): пульт пишет мысль кусками, отрезанными на паузах 0,4 с, и отдаёт каждый
  `POST /api/v1/listen?piece=N`; ответ несёт `thought` — как кусок кончает мысль и сколько ждать: обычная фраза 0,8 с,
  оборванная 3,5 с, «подожди» 20 с, короткое слово первым куском — сразу; потолок мысли — минута. Недосказанное после
  тишины не уходит: ждёт две минуты в пульте и склеивается со следующей фразой. Числа — в одном месте, в шлюзе.
- **Вопрос устройства** (`talk/asked.rs`): один на устройство и для слоя, и для «Мозга» (`Kind::Talk` — его ответ
  кончился вопросом). Срок — колонка 20 с, компьютер 60 с. Кончился без ответа — исход «промолчали»: ничего не
  делается, вопрос работы ждёт («Ждёт вас», `GET /api/v1/works?waiting=1`) и спрашивается ещё раз после следующего
  разговора на устройстве — один раз (`TalkLayer::remind`, поле `remind` в `done`). «Нет» и слово закрытия —
  «отказались». Исход хранится в вопросе работы (`outcome`, `askedAt`, `reminded`).
- **Закрытое окно** (`talk/window.rs`): фраза, которую микрофон услышал сам (`via: answer`, `why`: `question`, `work`,
  `ready`), принимается только как слово закрытия, ответ на вопрос слоя (пакет, потом «читатель» с действиями ответа),
  ответ на вопрос «Мозга», «и ещё…» / «как там» / «подробнее» о работе в фокусе (правила, потом «читатель» с действиями
  работы). Остальное — `dropped`: ни строки журнала, ни истории, ни дела модели.


Рядом: разговор помнится, пока идёт начатая с устройства работа, и ещё 30 минут (`DialogService::hold`); у запроса
журнала — откуда реплика (`origin`) и что потратила модель (`tokens`); речевой ответ — не длиннее 600 токенов, вызов,
обрезанный потолком, модель повторяет короче; агент мастерской кэширует историю (Claude); готовые фразы своим голосом
лежат запасом (`speech/tts/phrase_cache.rs`, до 20 МБ) — первая фраза строки слоя звучит сразу.

Every voice comes out at one loudness, -19 LUFS (`speech/audio/even.rs`, 29.12.2026). `OwnSpeech` measures what the voice
server gave and applies a gain that belongs to the voice, not to the phrase, before the sound is kept, encoded or played.
Peaks are bent under -1 dBFS. A sound that comes ready in Ogg/Opus passes as it is: a helper's voice is evened on the
helper, and a cloud's voice asked for Opus is not evened. A change of how phrases are made needs a new mark in
`phrase_cache.rs` (`MADE`), so that the kept ones are made again.

## Thinking behind the door (`crates/duowave-brain/src/thinking/`, plan)

Built 27.11.2026 on the branch `thinking`, beside the audio stage 3; not merged yet.

- **`OurThinking`** implements the door's `Thinking`: a phrase in the door's words, its events (`begun`, `say`,
  `wait`, `ask`, `hands`, `work`, `follow`, `handoff`, `end`) out, `tell` and `notices`. A turn: the agent it is
  said to (`agent.rs`), the fast route as one list of steps (`fast.rs`: `answer`, `quick`, `door`, `works`,
  `assistant`, then the reader), the brain with the card (`card.rs`, `more.rs`) and the rounds' policy
  (`rounds.rs`).
- **The switch** (`switch.rs`) stands in front: per phrase ours or the talk layer's stand-in (`TalkThinking`), by the
  setting `thinking.implementation`; a second agent's Thinking by `to.agent` (`foreign.rs`). The computer's channel,
  the panel's chat and the station's session talk to it: the station sends plain phrases while the setting gives it
  ours, the default since 05.12.2026 (`{"station": "talk"}` brings back its own chain, `DialogThinking`); a lookup the
  router gives to Yandex goes to the station as the hand `ask_assistant`, which asks Yandex quietly; the
  brain goes on in the station's request of the journal (`RequestOffers`).
- **Everything is a setting**: `thinking` (`settings.rs`), one home-wide JSON value with a schema number, `GET`/`PUT
  /api/v1/thinking/settings`, the hidden developer options. Every number, list, order and variant has its default
  in code.
- **The card**: the catalog of groups (`catalog.rs`, `groups.json`), the place's usual tools (`usual.rs`, a part of
  the sleep), «спросить ещё» (`open`), the hands of the place as tools (`hands.rs`), three deliveries (`append`,
  `use`, Claude's `deferred`). `all` is live by default; the card runs in shadow beside it.
- **The turn's line** (`line.rs`) on `requests.thinking`: variants, the card's parts, each round's times and tokens,
  the first word, the waits, the shadow, «Чутьё»'s answers, what came next. `GET /api/v1/thinking/stats` gives the
  medians; «Журнал» shows a request's block «Мышление».
- **«Чутьё»** (`sense.rs`): Thinking's kinds as words steps wrapping today's code; **live voice** (`live.rs`): the
  same card as a live session's instructions, the pipeline as its fallback.

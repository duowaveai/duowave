# Голосовой тракт: колонка, слои, речь, ответ

Часть описания устройства DuoWave — [ARCHITECTURE.md](../ARCHITECTURE.md). Пути `src/…` — от `gateway/`.

## Как колонка попадает на сервер

Режим по умолчанию — **гибрид**: на колонке с root в `/system/vendor/quasar/quasar.cfg`
`aliced.uniProxyUrl` указывает на `ws://<сервер>:<порт>/uni.ws`, `aliced.uniProxyQuicUrl`
пустой. Активация, аккаунт и онлайн-конфиг остаются у Яндекса; к нам приходит только
голосовое соединение. Онлайн-конфиг Яндекса `uniProxyUrl` не перезаписывает (проверено
31.10.2026).

Голос Алисы для ответов шлюз берёт у Яндекса сам, через свою сессию, открытую учётными
данными колонки (см. «Ответ»). Как закрыть колонке прямой выход в Яндекс — в
плане.

Любые действия на колонке — только с согласия её владельца: сначала копия того, что меняется, и известный способ отката.

## Слои

| Слой | Что | Где (`gateway/src/`) |
|---|---|---|
| transport | WebSocket на axum, путь /uni.ws, одна сессия на соединение | `gateway/uniproxy/uniproxy_server.rs` |
| protocol | кадры: AAPI-protobuf \| поток звука `[u32 BE streamId][Ogg]`; кодек ↔ внутренняя модель | `gateway/protocol/` |
| session | состояние соединения, потоки, запросы (`VoiceRequest`), порядок отправки, отмена; живые сессии; режимы | `gateway/uniproxy/` (`station_session.rs`, `voice_request.rs`, `session_registry.rs`), `gateway/mode/` |
| speech | Ogg/Opus, VAD, конец фразы, распознавание, свой синтез; склейка фраз ответа в один поток Ogg | `speech/`, `gateway/uniproxy/spoken_answer.rs` |
| dialog | LLM со стримингом по фразам, инструменты, профили моделей, «Мозг», характер, история по устройству | `dialog/` |
| talk | разговор без колонки: «Как говорить с DuoWave» и замок «Своего», фраза пульта → «Мозг» → фразы ответа, голос фразы в WAV, пакеты языка | `talk/` |
| skills | каталог возможностей, маршруты (own/yandex/off), быстрые правила, наши реализации | `skills/` |
| yandex | одна сессия uniproxy на колонку с её учётными данными: синтез, push, маршрут «Яндекс»; ретрансляция | `gateway/yandex/`, `gateway/uniproxy/` (`yandex_relay.rs`, `relay_session.rs`) |
| media | /media и свой audio_play: радио, музыка, сказки | `gateway/media/`, `skills/media/` |
| calls | узел звонков: WebRTC-страница, клиент колонки по HTTP, переходники LiveKit, SIP и Telegram | `calls/` (только сборка для ПК) |
| operations | домашние сети (доступ к отладке), срок хранения журналов, присмотр за колонкой и оповещения | `operations/` |
| placement | где работает шлюз: что где доступно, состояние шлюза, файлы и команды колонки, сборка колонки внутри компьютерной, пара, пакет настроек и копии, переходы | `core/availability.rs`, `placement/` |
| helpers | помощники: список по порядку, договор, выбор дороги, регулятор, «Где сейчас», модели помощников; встроенный помощник и связь из-за роутера | `helpers/` |
| home server | `/home/v1` на компьютере — ответы помощника; прежние маршруты домашнего сервера (`/api/v1/home-server*`) поверх списка помощников | `home_server/` |
| observability | журнал событий, запись звука, таймлайны запроса и ответа, отладочный API | `gateway/observability/`, `gateway/debug/` |

Внутренняя модель (`src/gateway/protocol/protocol_types.rs`) — свои типы событий, не JSON-формат старых
прошивок. Кодек (`aapi_codec.rs`) переводит провод в модель и обратно; сессия не знает про protobuf. Типы
провода (`pb`) собираются из `crates/duowave-yandex-station/proto/station-protocol.proto` при сборке
(`crates/duowave-yandex-station/build.rs`, protox и prost, без protoc).

## Речь (этап 2, `src/speech/`)

Один `SpeechPipeline` на голосовой запрос; все решения — по времени звука, без таймеров:

```
байты колонки → OggOpusDemuxer (цепочки по OpusHead) → OpusPcmDecoder (16 кГц) → буфер PCM
  до SpotterEnd буфер с «Алисой» держится; на SpotterEnd:
  GainStage: усиление по самому громкому окну «Алисы» (до −20 dBFS, не больше +40 дБ); без «Алисы» в звуке
  (дослушивание после вопроса, кнопка, своё слово) — усиление последней «Алисы» сеанса, а если в сеансе её не было
  (перезапуск, переподключение, только своё слово) — середина последних пяти «Алис» колонки (state
  `wake_word_gain` в базе), до первой — AUDIO_GAIN_NO_WAKE_WORD_DB (30 дБ): наибольшее делает шум комнаты речью
  для VAD по энергии
  VAD окнами по 32 мс (в т. ч. по буферу — для поиска начала «Алисы»): Silero в сборке с --features silero,
  без неё — по энергии (VAD_ENGINE=energy)
  Endpointer: guard 320 мс → начало речи (96 мс) → конец: 700 мс тишины | нет речи 5 с | 15 с речи
→ звук для распознавания: от начала «Алисы» − 200 мс до конца речи + 200 мс, паузы длиннее
  500 мс сжаты, одно усиление на всю фразу без клиппинга
→ OpenAI-совместимое /audio/transcriptions (GigaAM в asr-server/ или облако)
→ очистка текста: «Алиса» (и до двух слов перед ней), известные галлюцинации
→ текст пустой: второй заход — весь звук после «Алисы» без вырезок VAD (шёпот, речь издалека)
```

Распознавание на лету (`InterimRecognition`, общее для сессии и `duowave replay`):

```
VAD слышит команду  → раз в 500 мс нового звука: речь, вырезанная VAD → текст в промежуточные
VAD молчит после «Алисы» (guard + 500 мс) → весь звук после «Алисы» → слова есть? это тихая речь:
  тайм-аут «нет речи» снят, текст — в промежуточные, конец — когда текст не менялся 2 с
  (ASR_QUIET_END_MS; пустой результат не считается «не менялся»), финальное — по всему звуку
```

Сессия: `VoiceInput` → `InputStartAck` и промежуточные `AsrResult` раз в 300 мс → пока
человек говорит, фраза распознаётся «на лету» не чаще раза в 500 мс нового звука, и
промежуточные несут этот текст → конец фразы (или колонка закрыла поток сама — распознаём
то, что успели записать) → распознавание (промежуточные идут и во время него) → финальный
`AsrResult` → закрытие потока колонки (если она не закрыла его сама) → `SpotterValidation` →
`AliceResponse`. Отмена, новое «Алиса» или разрыв соединения прерывают запрос молча, вместе с
запросами к распознаванию. Распознавание на лету одно за раз и отменяется финальным.

`SPOTTER_WAIT_MS`: если `SpotterEnd` не пришёл, началом команды служит перезапуск потока Ogg,
а без него — 2,5 с звука (активация не голосом).

## Ответ (этапы 3–4, `src/dialog/`, `src/gateway/yandex/`, `src/gateway/uniproxy/spoken_answer.rs`)

```
текст команды → DialogService: системный промпт (файл перечитывается) + дата и время по
  часовому поясу колонки + история устройства (8 пар, 5 минут)
→ LLM потоком: Claude (Opus 5.5, effort low, server-side fallback) | OpenAI-совместимый | echo
→ PhraseSplitter: первая фраза — как только готово предложение; дальше — предложения от 40
  знаков; разметка убирается
→ каждая фраза сразу в YandexSession: своя сессия uniproxy (заголовки рукопожатия и кадр
  SynchronizeState колонки, открывается ещё пока человек говорит) → TtsGenerate → TtsSpeak +
  Ogg/Opus + закрытие потока
→ SpokenAnswer: звук фраз по порядку → OggOpusJoiner (один serial, OpusHead первой фразы,
  granule подряд, EOS только на последней странице)
→ колонке: AliceResponse, когда первая фраза уже звучит (ждём до 400 мс остаток текста — он
  идёт в ответ и решает should_listen) → TtsSpeak (наш чётный поток) → звук → закрытие потока
```

Новое «Алиса», `CancelRequest`, закрытие колонкой нашего потока или разрыв прерывают ответ:
LLM и синтез отменяются, поток закрывается с `CANCEL`. Модель молчит дольше `LLM_TIMEOUT_MS`
или падает до первой фразы — звучит «Не получилось получить ответ.»; фраза без звука
пропускается; если не озвучилось ничего — `AliceResponse` с одним текстом. `TtsGenerate` от
самой колонки (`alice-say.py`, вокализация) озвучивается так же, без `AliceResponse`.

## The assistant's voice and the services behind it

`OwnSpeech` (`crates/duowave-speech/src/tts/own_speech.rs`) says every phrase that is not said by Yandex. What is
common to all voices is in it: the queue, the time a phrase may take, the cancel, the ready phrases, Yandex's markup taken
out, the sound made for a speaker (Ogg/Opus) or a computer (WAV). The request itself goes one of two ways:

- The common form, `POST /audio/speech`: the home's own servers, an address of one's own, most clouds. No code is needed.
- A form of the service's own: one file in `crates/duowave-speech/src/services/`, behind the trait `Says`: OpenAI,
  Gemini, ElevenLabs, Soniox. OpenAI's current models speak only over a WebSocket (`openai_voice.rs`). They are made for
  a talk and may stray from the text, so the words they said are compared with it before the phrase is heard.

A Russian text goes to the home's own voices and to OpenAI's with its numbers in words (`tts/say_numbers.rs`): days and
years, phones, sums, «1-й», «млн». From digits some voices are silent and OpenAI's says other numbers. OpenAI's gets long
numbers in words in nine more languages (`tts/say_long_numbers.rs`).

**A card for every service** (`services/cards.rs`): whose key it takes and how such a key begins, the models and the last
day of one, the voices, what an hour costs, its form when it is not the common one. The setting (`cloud_speech.rs`), the
panel, the apps' voices and «Выход в интернет» read the cards and name no service themselves. Hearing stands on the same
cards: by phrase in the common form or behind `Hears`, while one speaks by a line (`services/line.rs`), and in a live talk
([talk-by-voice.md](talk-by-voice.md), «A live model in a call»).

How a service is replaced and how a new one is added:
plans/audio-providers.md, «The interface».

## «Чутьё» and decision models

The short questions about a phrase (answer myself or give it to the agent, a screen command or talk, which act on which
work) are asked of «Чутьё» (`crates/duowave-sense`), a cascade: the words of the language pack, then a small model, then
the seat, which is the fast model. The talk and Thinking ask their own gateway's (`TalkLayer::sense`): the desktop app
starts its gateway again inside one program (the first password, a new port), and the one before knows neither the
providers added since nor their keys. The ears, which know no gateway, ask the one set last (`sense::home`).

Since sense-decision-models, stage А, the small step may stand on a decision model,
chosen on «Мозг» in the row «Модель решений»:

```
phrase → the words (a rule is sure: done, no model)
       → the decision model: a state and closed questions in, a probability for each answer out
           (`dialog/sense_decisions.rs` builds the request, `dialog/llm/decisions.rs` sends it)
           sure at its bar → the answer stands
           unsure, late, down, resting after three failures → passes the question on
       → the seat (the fast model), as before
```

A kind goes on for a decision model only after its check passed in the home's language. The bar and the wait of a kind
come from that check (`dialog/sense_models.rs`). Every call is a model deal on the seat «Чутьё», so «Расход» shows it,
and the journal (`sense_journal`) names the model of each step and why it gave no answer.

### One reading at the door

Since stage Б of the same plan a phrase's questions reach the decision model in one request, not one request each:

```
phrase → the door's switch: its place, whose it is, the turn before it stopped
       → the reading is planned (`OurThinking::plan`): every question this phrase will be asked, each made by the
           part that asks it, with the picture of the moment (`talk/reading.rs`). Nothing is sent yet
       → the first question that reaches the decision model sends the reading: one request with all of them
           (`sense_decisions::reading`); every other part of the phrase waits for the same answer
       → each part reads its own answer with its own bar; unsure, late, failed → the seat, as before
```

The computer's and a phone's ear, voices and speaking over the answer are drawn in [talk-by-voice.md](talk-by-voice.md).

An ear that tells voices apart says with each phrase whose voice it is (`Who::voice`, `channel/voices.rs`;
plans/voices-apart.md). Another's voice in the open window is read first of all for whether it is said to
the home, before «сам или агенту», and its words go into no work unasked.

A phrase typed in the panel's chat passes no switch. It is planned where it enters our Thinking
(`thinking/panel.rs`), the same way, with no `screen` question.

A reading is kept by its phrase's lane (`Origin::lane`, `talk/lanes.rs`): a written phrase has its own, so several
written one after another do not take each other's, and a device's next spoken phrase takes the place of the one before.
By the lane go also the word of «Чутьё» that a phrase is the face's, who acted on a phrase, what became of one the act
question passed on (its row of the journal), and a phrase given back by «Ответить быстро». The face's picture is
made for the phrase it answers (`TalkLayer::recent_to`).

| In the request | Asked when | What is done with the answer |
|---|---|---|
| `screen` | the screen part takes phrases by their meaning, at the computer | the switch's own question |
| `who`, `to` | «Сам или агенту» is asked of the phrase | the question `agent` |
| `act`, `work` | works act on the device | the question `act`: the act on a work, with no face |
| `reply` | a question of ours is open | written with the turn's line |
| `for_us` | the window is open, or «Разговор» goes | written with the turn's line |
| `groups` | always | written with the turn's line |

- A part gets a reading's answer only for the question planned at the door, word for word (`Reading::covers`). So the
  parts ask the door's question itself: «сам или агенту» takes its state, and the act is asked as planned while the
  device's moment is the same for an act (`aim::at_door`). A question that changed since is asked alone. A phrase said
  inside a task is planned too, so its part finds the question made at the door, but a decision model is not asked it:
  it goes to the seat at once.
- The reading is a model step of its own before the small one, named `<provider>/<model>+reading` in the journal, so
  its numbers stand apart from the same model asked alone. A kind is taken from readings only after its own check,
  asked as a reading asks it, passed in the home's language; until then the reading is asked beside and only written.
- Its deal is `sense:reading` (a check's `sense:reading.check`). A reading that failed or came later than 1.5 s
  counts once toward the model's rest, however many questions waited for it. While readings rest, each question is
  asked alone.
- A decision model writes nothing. When its `agent` begins a new task, the fast model is asked for the task's name and
  its first sentence (`sense_models::words`, the deal `sense:words`), up to 1.5 s and never past the phrase's cap. None in
  time: the plain words of the language (`first.rs`, `worded`).
- What the reading was sure of about the works, in a phrase «Чутьё» then left to the face (no act on them, or a new
  task apart from them), is one line of the face's picture for that phrase (`talk/recent.rs`).
- A phrase still waits for `screen` before Thinking starts. What changed is that the answers of `agent` and `act`
  come with the screen's, so nothing more is waited for after it.

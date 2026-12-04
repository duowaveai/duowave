# DuoWave: архитектура

Сервис говорит с Яндекс Станцией на её собственном голосовом протоколе (uniproxy) и
направляет речь в наши распознавание, LLM и синтез. Это своя реализация, а не перенос чужого
кода: протокол описан по наблюдаемому поведению колонки и минимальной схеме полей
(`crates/duowave-ears/proto/station-protocol.proto`), которая нужна для совместимости.

Шлюз — одна программа `duowave` на Rust (`gateway/`, [README](../gateway/README.md)). Она работает на компьютере, в
Docker или на самой колонке — тогда без тяжёлых частей (`--features station`). Пульт — веб-приложение на React
(`panel/`), вшитое в программу. Новые возможности приходят пакетами (`packages/`, код в QuickJS или WASM) и
приложениями-программами (`apps/`): отдельно от ядра, со своими правами и бюджетом памяти ([как написать
своё](plugins/AUTHORING.md)).

## Путь одной фразы

На колонке с root адрес голосового сервера (`aliced.uniProxyUrl` в `quasar.cfg`) указывает на шлюз. Активация и
аккаунт остаются у Яндекса, к нам приходит только голосовое соединение.

```
колонка ──/uni.ws──▶ протокол ──▶ слух ─────────▶ «Мозг» ──────────────────▶ голос ─────────────▶ звук ответа колонке
                     gateway/     speech/         skills/: маршрут           speech/tts или
                                  VAD, текст      own · yandex · off;        голос Алисы через
                                                  dialog/: модель            gateway/yandex/
```

Возможность, которую дом отдал Яндексу (маршрут `yandex`), уходит Яндексу как есть. Подробно — [голосовой
тракт](architecture/voice-path.md).

## Этажи

Модули шлюза стоят на этажах. Модуль пользуется своим этажом и теми, что ниже, — как в доме: из кухни спускаются в
подвал за банкой, а не наоборот. Этажи — крейты воркспейса (план): «Основание» —
`crates/duowave-base`, «Права» — `crates/duowave-rights`, «Поиск» — `crates/duowave-search`, «Голос» — `crates/duowave-voice`, «Мозг» —
`crates/duowave-brain`, «Уши» — `crates/duowave-ears`, «Приложения» — `crates/duowave-apps`, «Дом» —
`crates/duowave-home`, «Только компьютер» — `crates/duowave-pc`; «Программа» — `gateway/src/` (крейт `duowave`). Каждый
крейт и программа передают модули нижних под их же именами, так что `crate::config` в любом крейте и `duowave::config`
снаружи читаются как раньше; стены между крейтами держит сам компилятор. Тесты, которым нужен весь шлюз (`App`), живут в программе
(`gateway/src/whole_tests`); общие тестовые заготовки крейтов — за фичей `testing`.

| Этаж (снизу вверх) | Что там | Модули |
|---|---|---|
| Дверь | the door between the audio interface and Thinking: its messages, the `Thinking` trait, a hand's spec (`crates/duowave-door`, none of our floors under it) | `door` |
| Основание | настройки и `.env`, база SQLite и миграции, секреты, исходящий HTTP, ответы API и кто спрашивает, языки, общие типы и события, домашние сети и сроки хранения | `config` `storage` `secrets` `utils` `platform` `locale` `core` `settings` `operations` |
| Чутьё | one judge of phrases for both sides of the door: is the thought over, is it ours, what a phrase in the window is (`crates/duowave-sense`) | `sense` |
| Права | ядро «Связей» — адреса, ступени, правило, цепочка вызова, согласие, журнал, договор поставщика, сохранённые связи; люди, роли и ключи API | `rights` `access` |
| Поиск | one search of the home for the model and, later, for agents: the source's contract, the registry, the FTS5 index in the same database, words of any language split and stemmed (charabia, rust-stemmers); each floor above brings its own sources — «Мозг» the works and the chat, «Уши» the journal ([contract](architecture/search.md), plan) | `search` |
| Голос | VAD, распознавание, синтез, конец фразы; заглушки своих голосов и магазина моделей¹; договор «уха» — что ухо говорит о себе, что умеет (громкость, плеер, таймеры…), режимы дома и выбор «колонка или микрофон» | `speech` `voice_lab` `models` `ear` |
| Мозг | модели и дороги к ним, вход к поставщикам, разговор без колонки, память, характеры, навыки и маршруты, долгие задачи, ночная работа; the inbox, the clock, the outbox and «Распределитель» | `dialog` `router` `oauth` `talk` `thinking` `memory` `characters` `skills` `tasks` `sleep` `inbox` `clock` `outbox` `dispatch` |
| Уши | переходники ушей к договору — сейчас один, Станция Яндекса: её протокол, сессии и команды, связь с Яндексом (за фичей `yandex-station`), медиа, журнал и отладка; колонки и их одобрение; слово-активатор; живой канал пульта; журнал запросов; the computer's own voice channel (feature `computer-ear`, the computer's build only) | `gateway` `stations` `activator` `live` `requests` `channel` |
| Приложения | движок пакетов (QuickJS, WASM), приложения-программы, «Связи» наверху — карточки, маршруты пульта, поставщики, возможности, подключения, MCP, экран, MIDI, протокол клиента (лента «Сейчас» для пульта и телефона) | `plugins` `apps` `bus` `capabilities` `client` `connectors` `mcp` `screen` `midi` |
| Дом | где работает шлюз, помощники, дом и устройства, домашний сервер, выход в интернет, обновления, `/health` | `placement` `helpers` `home` `home_server` `egress` `updates` `health_status` |
| Только компьютер² | звонки (WebRTC, LiveKit, SIP, Telegram), работы агентов; компьютерные части модулей нижних этажей под их же именами — лаборатория голоса и магазин моделей, своё распознавание и свой голос, голоса персонажей, «быть Турбо» (встроенный Турбо, приём связи, «Помогаю», поиск дома), устройства Турбо, установка колонки по SSH и её поиск, переезды, наблюдение за шлюзами колонок, запуск программ MCP, ElevenLabs, разрешения системы (локальная сеть, микрофон, брандмауэр) | `calls` `works` `permissions` + части `voice_lab` `models` `speech` `characters` `helpers` `home` `home_server` `placement` `stations` `mcp` `capabilities` `platform` `settings` |
| Программа | сборка всего (`app.rs`), связи между модулями (`links/`), подключение этажа компьютера (`computer/`), вшитый пульт, команды разработчика | `app` `links` `computer` `panel` `tools` |

¹ На колонке лаборатория голоса и магазин моделей отвечают 501. ² В сборку для колонки не входит.

Ядро «Связей» — права для всего в системе — стоит на своём этаже «Права» сразу над «Основанием» (`rights`); наверху
в `bus` остались карточки, маршруты пульта и поставщики. «Мозг» говорит не со Станцией, а с договором «уха» на «Голосе» (`ear`): Станция, микрофон компьютера или своя
коробка — переходники к нему на этаже «Уши»; переходник Станции (`gateway/commands` и протокол) — за фичей
`yandex-station`, и DuoWave собирается без него.

Всё, что есть только у компьютера, — и сторона «быть Турбо» — на этаже «Только компьютер» (`crates/duowave-pc`). Его
кусок модуля нижнего этажа живёт там под тем же именем (`pub mod models { pub use duowave_voice::models::*; … }`), а в
нижнем модуле остаётся гнездо — маленький трейт (`CharacterVoicing`, `ComputerHome`, `PlacementComputer`,
`mcp_connection::Programs`): на колонке оно пустое и отвечает, как прежние заглушки. Программа подключает этаж в одном
месте — `gateway/src/computer/` (шаги сборки, запуск и остановка, маршруты, части для обработчиков) под одной пометкой:
в сборке колонки на его месте `computer/none.rs`, те же имена и ничего за ними. Что этаж компьютера есть в программе,
общий код спрашивает у `core::build::computer()` (его говорит `duowave_pc::install()` при старте).

The door and «Чутьё» (27.11.2026, the contract): the door is a crate below every
floor, so either side can move to a repository of its own and take the door by its version; «Чутьё» stands right above
«Основание» and gets its model steps from above. The audio side — the station's session, the computer's channel —
holds `Arc<dyn Thinking>` and talks to Thinking only through the door.

Always-on (05.12.2026, the plan): what comes to the home from outside (a Telegram message, a
timer's run, a work's result) is an event in one inbox (`inbox`, table `agent_inbox`), and one worker runs a
conversation's events as one turn, so a stop loses nothing and nothing is said twice. The clock (`clock`,
`agent_timers`) keeps every timer: an agent's watch and regular task, an app's rhythm, a delayed command. What the home
says first goes through the outbox (`outbox`, `agent_outbox`): rules A (quiet hours, the agent's freedom, limits per
source), then «Чутьё»'s judge `speak`. «Распределитель» (`dispatch`) picks who takes a task: the hands, Thinking or an
agent. «Чутьё» keeps its journal in `sense_journal`.

Этажи записаны в [`gateway/layers.json`](../gateway/layers.json), CI проверяет их скриптом `scripts/check-layers.mjs`
(меньше секунды, без сборки). С 24.11 исключений в нём нет: каждый этаж ходит только вниз, и новая связь вверх роняет
проверку. Что модулю нужно с этажа выше, приходит к нему словом этажом ниже, маленьким трейтом (его исполняет верхний
этаж) или крючком (`utils::http`).
Весь шлюз целиком (`App`) не берёт ни один модуль: маршруты берут только нужное (`Uses`, `Provides` из
`platform/http/state.rs` «Основания», образец — `locale/mod.rs`), а что модулю нужно от шлюза после сборки, даёт `links/`
(например, `src/links/helpers.rs`).

## Три правила

1. **Новое — в своё место, ядро не меняется.** Новую возможность сначала пробуем пакетом или приложением.
2. **Вверх — через трейт.** Если модулю нужен этаж выше, он объявляет маленький трейт того, что ему нужно, а
   `links/` реализует его поверх настоящего сервиса, и `app.rs` передаёт при сборке.
3. **Колонке — только нужное.** Что колонке не нужно, — на этаже «Только компьютер» (`crates/duowave-pc`, фича `pc`).
   У Лайт 2 свободно ~120 МБ памяти и ~34 МБ в `/data`, а программа уже ~20 МБ, и обновлению нужно место ещё на одну.

Пути `src/…` в документах — от `gateway/`. Комментарий в коде, что ссылается на `.ts`-файл, — про прежний шлюз на
Node, он в git под тегом `node-gateway-last` ([gateway/PORTING.md](../gateway/PORTING.md)).

## Подробно

| Раздел | Файл |
|---|---|
| Как колонка попадает на сервер, слои, речь, ответ | [architecture/voice-path.md](architecture/voice-path.md) |
| Платформа: люди, права, настройки, подключения; «Как добавить» настройку, право, маршрут, событие, миграцию | [architecture/platform.md](architecture/platform.md) |
| Где работает шлюз: компьютер, колонка, помощники | [architecture/placement.md](architecture/placement.md) |
| Дом и устройства | [architecture/home.md](architecture/home.md) |
| Пакеты и плагины, «Как называем и где работает» | [architecture/packages.md](architecture/packages.md) |
| Шина «Связи» | [architecture/bus.md](architecture/bus.md) |
| Search in the home: one tool, sources on their floors | [architecture/search.md](architecture/search.md) |
| Разговор без колонки, слой разговора | [architecture/talk.md](architecture/talk.md) |
| Thinking behind the door: `OurThinking`, the card, the rounds, the turn's line | [architecture/talk.md](architecture/talk.md#thinking-behind-the-door-cratesduowave-brainsrcthinking-plan) |
| Отладка — первый класс | [architecture/debugging.md](architecture/debugging.md) |
| Подводные камни протокола | [architecture/protocol-pitfalls.md](architecture/protocol-pitfalls.md) |
| Этапы, перенос с Node | [architecture/history.md](architecture/history.md) |

Как написать приложение — [plugins/AUTHORING.md](plugins/AUTHORING.md). Как собрать и запустить —
[gateway/README.md](../gateway/README.md).

# Приложение DuoWave

Шлюз для компьютера без командной строки: приложение для Windows, macOS и Linux ставит шлюз, запускает его,
держит значок в трее и показывает пульт в своём окне. Внутри — шлюз на Rust (крейт `duowave`, `../gateway`), тот
же, что программа `duowave`: оболочка на Tauri v2 собирается вместе с ним и запускает его в своём же процессе.
Ни Node, ни второго процесса нет.

## Как устроено

- `src-tauri/` — оболочка на Rust. При старте она пишет первый `.env` в папку данных (`PORT=7780`: на этот порт
  ходит колонка, адрес с портом шлюз сам записывает ей при подключении), запускает шлюз (`src/engine.rs`) с `DATA_DIR=<папка данных>` и открывает пульт
  `http://127.0.0.1:<PORT>/panel`, как только шлюз слушает порт. PORT приложение только читает: шлюз берёт его из
  `.env` сам. `GET /health` раз в несколько секунд говорит, отвечает ли шлюз и на связи ли колонка.
- Пульт вшит в шлюз при сборке (`gateway/build.rs` берёт `panel/dist`, скрипты и стили — сжатыми): `cargo tauri build`
  сначала собирает пульт (`beforeBuildCommand`: `pnpm --filter panel build` в корне репозитория).
- `src/` — заставка, пока шлюз запускается, и объяснение, если он не смог: порт занят (другой программой или уже
  работающим шлюзом) — тогда кнопка «Взять свободный порт»: приложение находит свободный (с 7780 и дальше), пишет его
  в `.env` и запускает шлюз на нём, а колонку, подключённую к прежнему порту, пульт предлагает переподключить; нет
  прав на порт, ошибка в `.env`, шлюз не запустился за 90 секунд.

Меню значка: «Открыть пульт»; «Сайт DuoWave» (duowave.ai в браузере); строка состояния (шлюз работает · колонка на связи / запускается / не отвечает /
остановлен); «Перезапустить шлюз»; «Запускать при входе»; «Не давать компьютеру засыпать»; «Папка с данными»;
«Журнал»; «Выход». Закрытое окно прячется, шлюз продолжает работать. Второй запуск приложения открывает пульт
первого. При входе в систему (`--autostart`) приложение стартует без окна.

При выходе шлюз останавливается мягко: закрывает соединения, журнал запросов и базу; если за 6 секунд не успел —
заканчивается вместе с приложением. Так же — по Cmd+Q, `kill` и концу сеанса Linux. Шлюз и приложение — один
процесс, поэтому упавшее приложение шлюза за собой не оставляет. Шлюз, остановившийся сам после 30 секунд
нормальной работы, приложение запускает снова; остановившийся раньше — нет, тогда оно показывает причину.

Окружение шлюза — только системное (PATH, HOME, прокси, сертификаты, переменные моделей) и `DATA_DIR`:
настройки шлюза берутся из `.env` папки данных, а не из оболочки, откуда запустили приложение. Куда что
класть внутри папки данных, решает сам шлюз. Программы, которые шлюз запускает (свои серверы моделей, голосовая
лаборатория), получают `DATA_DIR` и переменные моделей из `.env` папки данных: приложение ставит `DATA_DIR` и
`DUOWAVE_MANAGED=desktop` в своё окружение до старта.

### Слух: распознавание на этом компьютере

Шлюз в приложении распознаёт сам (`ASR_PROVIDER=local` по умолчанию, `gateway/src/speech/asr/local`,
docs/plans/speech-servers.md): GigaAM v3, Parakeet или Whisper в формате GGUF через transcribe.cpp — без Python,
сервера и порта. Модель работает в процессе-исполнителе: это та же программа приложения, запущенная с
`--asr-worker` (`main.rs` проверяет флаг первым делом — ни окна, ни значка). Шлюз говорит с исполнителем по его
stdin и stdout; закрылось или упало приложение — stdin закрыт, исполнитель заканчивается сам. Упал или завис
исполнитель — шлюз поднимает новый; отказала видеокарта — дальше процессор.

- Модель скачивается при первом запуске в `<папка данных>/speech/models/` (GigaAM v3 — 274 МБ), сверяется по
  SHA-256; журнал исполнителя — `<папка данных>/speech/logs/asr-worker.log`.
- Свой сервер распознавания вместо этого — `ASR_BASE_URL` (или `ASR_PROVIDER=openai`) в `.env` папки данных.
- Mac на Apple Silicon считает на Metal, Intel Mac, Windows и Linux — на процессоре (видеокарты Vulkan — следующий
  шаг плана).
- «Запускать при входе» приложение включает один раз, при первом запуске (сборка для выпуска): после перезагрузки
  слух и шлюз встают сами. Отметка — `autostartSet` в `desktop.json`.

Проверить распознавание без приложения: `duowave asr-check [--compare] фраза.wav…` (сборка с `local-asr`) — фразы
через исполнитель, с `--compare` — и через сервер `ASR_BASE_URL` рядом.

### Свой голос: сервер Silero и Piper ставит и держит приложение

Без `TTS_OWN_URL` в `.env` свой голос — сервер приложения (`gateway/src/speech/tts/managed.rs`, порт 8091, только
этот компьютер). Первый выбранный голос Silero или Piper просит «Свой голос (Silero и Piper)»: ~250 МБ на Mac,
~450 МБ в Windows и Linux. После «скачать» приложение ставит среду через uv:
- Python 3.12 и PyTorch: на Mac — с PyPI, в Windows и Linux — сборка для процессора;
- библиотеки сервера;
- Piper — отдельной средой (GPL-3.0, отдельный процесс).

Потом голос скачивается и включается сам.

- Где лежит: `<папка данных>/speech/tts/` — Python, `env-<хэш>`, `ready.json`, журналы `logs/install.log` и
  `logs/tts-server.log`. Piper — по короткому пути `~/.duowave/piper-<хэш>` (в Windows `%LOCALAPPDATA%\duowave\`):
  espeak-ng внутри Piper не находит свои данные дальше ~160 символов пути.
- Сервер работает, пока говорит голос Silero или Piper. Упал — поднимается снова; три сбоя за 5 минут — пауза и
  «Повторить» в пульте. Запущен с трубкой на stdin (`--exit-with-parent`): приложение закрылось или упало — сервер
  заканчивается сам.
- Новая версия приложения с другими закреплёнными пакетами ставит среду рядом и переключается на неё.

uv приложение несёт с собой (`bundle.externalBin`, закреплённый 0.13.5 с проверкой SHA-256 —
`scripts/release/fetch-uv.py`, его запускают CI и сборка): ставить uv руками не нужно ни своему голосу, ни голосовой
лаборатории. Приложение передаёт шлюзу путь к нему в `DUOWAVE_UV`. Перед первой сборкой у себя:

```sh
python3 scripts/release/fetch-uv.py     # uv для своей системы — в desktop/src-tauri/binaries/
```

### Что лежит рядом с программой

Рабочая папка шлюза — ресурсы приложения (`Contents/Resources` в .app, папка программы в Windows и Linux): там
`clone-server/` — код сервера своих голосов для голосовой лаборатории (`server.py`, `imprint.py`, `voicelab/`,
`requirements/`), без `runtime/`: движки ставятся на каждый компьютер в папку данных. Миграции базы, пульт и
поставляемый контент (`radio.json`, `README.md` для `content/`) вшиты в программу.

Сборка приложения — с возможностями шлюза по умолчанию (`pc`): подключение колонки по SSH, свои серверы моделей,
голосовая лаборатория. С `silero` — конец фразы слышит модель Silero VAD (ONNX Runtime через ort: готовая библиотека
скачивается при сборке и входит в программу; модель `assets/silero_vad.onnx` лежит в ресурсах приложения). На том же
движке в тени работает Smart Turn (`assets/smart-turn-v3.2-cpu.onnx`, тоже в ресурсах): оценивает, договорил ли
человек. Кроме Mac на Intel (у ort нет готовой библиотеки) и Linux на x86_64 (готовой библиотеке нужны glibc 2.38 и
libstdc++ новее, чем в Ubuntu 22.04, на которой собирается приложение): там конец фразы шлюз слышит по энергии, а
Smart Turn не работает. Без звонков (`livekit`, `webrtc`): им тоже нужны готовые библиотеки, а в приложении они пока
не нужны.

## The computer's own ear and voice

Stage 3 of the audio interface (docs/plans/audio-interface-3.md, part К). The app gives the gateway its audio port
(`src/audio_port.rs`): one AVAudioEngine, the capture a tap on its input brought to 16 kHz mono, the speech through its
player node, so macOS's voice processing (the echo cancelling FaceTime uses) knows what is played; it switches on while
the computer listens or speaks and the engine stops 3 s after both end. The orange dot of the microphone shows while
it hears. The microphone's access is asked at the first press; `Info.plist` explains it as the talk.

- **The key** (`src/hotkey.rs`): the key «Сказать» is kept by the gateway (`talk_key`, ⌥Space by default) and
  registered with the system — pressed, the computer listens; let go after holding, the thought ends. Another program
  may hold it: the panel says so. In the mode «Колонка» the key brings the window and the panel's own microphone.
- **The strip** (`src/strip.rs`): a window without a frame at the top of the screen, over the others, never taking
  the focus, showing the panel's `#/voice-strip` while the computer talks.
- **The echo check**: «Настройки» → «Микрофон» → «Проверить» — the computer says a phrase and listens to itself; when
  it does not hear its own words, speaking over it stops it.
- **The word**: with an activator app on the computer, «Слушать слово» keeps the capture on, plain, and gives its
  sound only to the word's program on 127.0.0.1, by the station's own protocol.

## Где данные и журнал

| | Данные (`DATA_DIR`, там же `.env`) | Журнал шлюза |
|---|---|---|
| macOS | `~/Library/Application Support/app.duowave.desktop/` | `~/Library/Logs/app.duowave.desktop/gateway.log` |
| Windows | `%APPDATA%\app.duowave.desktop\` | `%LOCALAPPDATA%\app.duowave.desktop\logs\gateway.log` |
| Linux | `~/.local/share/app.duowave.desktop/` | `~/.local/share/app.duowave.desktop/logs/gateway.log` |

В папке данных — всё, что пишет шлюз: база и её ключ (`state/`), журналы сессий, контент, голоса, лаборатория
своего голоса, журналы моделей. Там же `desktop.json` (настройки приложения). В `gateway.log` — журнал шлюза и
строки самого приложения с пометкой `[app …]`; больше 10 МБ — при запуске приложения прошлый уходит в
`gateway.log.1`. Удаление приложения папку данных не трогает.

`DUOWAVE_DATA_DIR=<папка>` при запуске приложения заменяет папку данных, журнал тогда пишется в её `logs/`. Это
для проверок и переносной копии.

## Сборка

Всем системам нужны Rust (rustup) и Tauri CLI, для пульта — Node 26 и pnpm 11, для распознавания (transcribe.cpp
собирается из C++) — CMake и компилятор C++ (на Mac — Command Line Tools, в Windows — MSVC, в Linux — g++):

```sh
cargo install tauri-cli --version "^2" --locked
pnpm install                                   # в корне репозитория: vite для пульта берётся оттуда
cd desktop/src-tauri
cargo tauri build                              # пульт, затем приложение и все установщики своей системы
```

Каждую платформу собирают на ней самой (в CI — на своём раннере).

### macOS

- Xcode Command Line Tools.
- `cargo tauri build --bundles app` — `target/release/bundle/macos/DuoWave.app`, `--bundles dmg` — образ.

### Windows

- Visual Studio Build Tools (C++), WebView2 (есть в Windows 10 и 11).
- Установщики: NSIS (`target/release/bundle/nsis/`, ставится в профиль пользователя, без прав администратора) и
  MSI (`bundle/msi/`, на весь компьютер).
- Порт бывает занят другой программой: приложение скажет и предложит свободный.
- При первом запуске Windows спросит про брандмауэр: шлюзу нужна частная сеть, иначе колонка его не найдёт.

### Linux

- Пакеты для Tauri, для Debian и Ubuntu:
  `sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`.
- Установщики: deb, rpm, AppImage.
- Порты ниже 1024 (например, 80, если его задали в `.env`) на Linux открывает только root. Приложение, не открыв
  порт, покажет команду: для deb и rpm —
  `sudo setcap cap_net_bind_service=+ep <программа приложения>` (путь — в подсказке, обычно
  `/usr/bin/duowave-desktop`). Для AppImage (setcap внутри образа не работает) — всем программам:
  `sudo sysctl -w net.ipv4.ip_unprivileged_port_start=80`, навсегда — та же настройка строкой в `/etc/sysctl.d/`.
- Значок в трее — через AppIndicator; в GNOME нужно расширение AppIndicator.

### В CI

`release.yml`, задача `desktop`: матрица `macos-15-intel` (на нём собираются обе сборки для Mac, для Apple Silicon
и для Intel), `windows-latest`, `ubuntu-22.04` (x64), `ubuntu-24.04-arm` (arm64). Node и pnpm там только для пульта;
собирает закреплённый Tauri CLI (`scripts/release/tauri-cli`). Сборки для Mac затем подписывает задача `mac-sign`
(раздел «Подпись»). Зависимости Rust выпуск берёт из кэша, который раз в сутки греет
`warm-cache.yml` на `main` (прогон по тегу видит только кэш своего тега и `main`). `ci.yml`, задача `desktop`:
`cargo fmt`, `cargo clippy` и `cargo test` приложения на Linux.

## Подпись

Без подписи приложение работает, но система пугает при установке.

- **macOS.** Выпуск подписывается сертификатом владельца «Developer ID Application» (Apple Developer Program) и
  проходит нотаризацию Apple. Это делает задача `mac-sign` в `release.yml` после сборки, в окружении «release», как и
  ключ обновлений: сертификат не попадает в задачи, где запускается чужой код. Сама подпись — в
  `scripts/release/mac-sign.sh`: программы внутри приложения с hardened runtime, приложение с `entitlements.plist`,
  подписанное приложение — в образ .dmg на место прежнего, образ подписывается и уходит Apple на нотаризацию. Ответ
  Apple покрывает и образ, и приложение внутри, поэтому проверка одна на каждый Mac: скрепка (staple) ставится на
  образ и на приложение из архива обновления. Приложение внутри образа без своей скрепки: при первом запуске macOS
  сверится с Apple через интернет. Архив обновления собирается заново уже из подписанного приложения, и только потом
  `sign` подписывает его ключом обновлений.

  Зачем. Подпись Developer ID называет команду разработчика, а не хэш одной сборки. Поэтому macOS узнаёт каждую новую
  версию как то же приложение: разрешения (микрофон, «Универсальный доступ» для диктовки, запись экрана и звука) и
  «Разрешить всегда» у ключа шлюза в «Связке ключей» остаются после обновления. Скачанное приложение открывается без
  предупреждения Gatekeeper. С подписью ad-hoc каждая версия для macOS была новым приложением и спрашивала всё заново.

  Секреты окружения «release» (Settings → Environments → release):
  - `APPLE_CERTIFICATE` — файл .p12 сертификата «Developer ID Application» с закрытым ключом, в base64
    (`base64 -i DeveloperID.p12 | pbcopy`);
  - `APPLE_CERTIFICATE_PASSWORD` — пароль, заданный при выгрузке .p12;
  - `APPLE_API_KEY` — Key ID ключа App Store Connect (Users and Access → Integrations → Team Keys, роль Developer);
  - `APPLE_API_ISSUER` — Issuer ID на той же странице;
  - `APPLE_API_PRIVATE_KEY` — содержимое файла `AuthKey_<Key ID>.p8` (скачивается один раз).

  Без `APPLE_CERTIFICATE` сборки для Mac выходят как собраны: бандл подписан ad-hoc целиком
  (`bundle.macOS.signingIdentity: "-"`), Gatekeeper пишет, что разработчика не удалось проверить, открыть можно в
  «Системные настройки → Конфиденциальность и безопасность» → «Всё равно открыть». Ad-hoc нужен именно целиком: иначе
  подписан только сам файл программы, ресурсы — нет, и скачанное приложение macOS называет «повреждённым» без кнопки
  «Всё равно открыть» (так было в 0.1.0). С сертификатом, но без ключа API выпуск останавливается: подписанное, но не
  нотаризованное приложение Gatekeeper не пускает.

  Переход и что нельзя менять. Первая версия с Developer ID у каждого спросит разрешения и доступ к «Связке ключей»
  ещё раз: подпись сменилась. Дальше не спрашивает. Старую строку DuoWave в «Универсальном доступе» лучше удалить
  минусом. `identifier` (`app.duowave.desktop`) и команда разработчика остаются навсегда: новая команда снова сбросит
  всем разрешения. Продлённый сертификат той же команды ничего не сбрасывает.

  Пробная сборка на своём Mac (нужен сертификат в «Связке ключей»):
  `scripts/release/mac-sign.sh --no-notarize <папка>/DuoWave.app`. Она подписывается той же командой и тем же
  `identifier`, поэтому получает те же разрешения, что и установленная DuoWave. Нотаризация пробной сборке не нужна:
  она не скачивалась. Программ в приложении две: сама программа (с `entitlements.plist`: микрофон и виртуализация
  для агента) и `uv`. Вложенных бандлов нет; появится — скрипт остановится и скажет об этом.
- **Windows.** Сертификат подписи кода (OV или EV; с 2023 года ключ — только на токене или в облачном HSM; Azure
  Trusted Signing — недорогой вариант). Без подписи SmartScreen показывает «Система Windows защитила ваш
  компьютер» → «Подробнее» → «Выполнить в любом случае». В Tauri — `bundle.windows.certificateThumbprint` или
  `bundle.windows.signCommand`.
- **Linux.** deb, rpm и AppImage подписи не требуют; репозиторий пакетов подписывают ключом GPG.

## Обновления

`tauri-plugin-updater` подключён, но выключен, пока нет ленты выпусков: в `tauri.conf.json` адрес-заглушка на
`.invalid`, и приложение с таким адресом обновления не проверяет. Включить:

1. Ключ подписи уже создан (06.11.2026, `cargo tauri signer generate`): открытый — в `plugins.updater.pubkey` и в
   `gateway/updates.pub` (им же шлюз на Rust проверяет свои обновления), закрытый — у владельца в
   `~/.tauri/duowave-updates.key`, вне репозитория. Его содержимое — в секрет CI `TAURI_SIGNING_PRIVATE_KEY`,
   `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` — пустой. Потеряется ключ — установленные приложения больше не обновятся.
2. `plugins.updater.endpoints` — лента, например
   `https://github.com/<владелец>/<репозиторий>/releases/latest/download/latest.json`; `latest.json` пишет
   tauri-action.
3. `bundle.createUpdaterArtifacts: true` — сборка начнёт подписывать архивы обновлений.

Тогда приложение проверяет ленту через 30 секунд после запуска и потом раз в час. Если есть новое, оно добавляет
в меню «Обновить до X» и один раз на каждую версию показывает уведомление macOS (какую версию уже показало, помнит
файл `update-notified` в папке данных). Шлюз внутри видит ту же ленту и показывает то же предложение в пульте:
точка на «Дом», строка «Доступна версия X» на главном экране, а в «Дом → Шлюз → Обновления» — что нового и
кнопка. Открытый раздел «Обновления» сам спрашивает ленту, если с прошлой проверки прошло больше 10 минут. Его «Обновить» ставит обновление
приложения через тот же `tauri-plugin-updater`. Перед установкой шлюз останавливается, после неё приложение
перезапускается. Обновляются .app (macOS), NSIS и MSI (Windows), AppImage (Linux); deb и rpm — через менеджер
пакетов.

## Не давать компьютеру засыпать

Спящий компьютер оставляет колонку без шлюза. Пока шлюз работает, приложение не даёт системе уснуть, экран
гаснуть может. На macOS — `caffeinate -is -w <pid приложения>` (так шлюз владельца работает и сейчас; `-s`
действует только от сети), на Windows — `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`, на
Linux — `systemd-inhibit --what=idle:sleep`. Запрет снимается, когда шлюз останавливается, когда приложение
закрывается и когда пункт меню «Не давать компьютеру засыпать» выключен. По умолчанию пункт включён; выбор
хранится в `desktop.json` в папке данных. Закрытая крышка ноутбука без внешнего экрана усыпит его всё равно.

## Разработка

- `cargo tauri dev` в `src-tauri/` собирает пульт (`beforeDevCommand`) и запускает оболочку с заставкой из
  `src/` (сборщика нет). В отладочной сборке шлюз читает пульт из `panel/dist` с диска, а не из программы.
- Чтобы не мешать работающему шлюзу: `DUOWAVE_DATA_DIR=/tmp/duowave-test cargo tauri dev`, а в
  `/tmp/duowave-test/.env` заранее — свободный порт (`PORT=18080`) и `STATION_OFFLINE_ALERT_MIN=0`.
- `cargo test` в `src-tauri/` — первый `.env`, окружение шлюза, проверка `/health`, занятый порт и ошибка в `.env`,
  запуск, ответ и остановка шлюза в процессе, журнал, настройка сна.
- Значки: `cargo tauri icon ../icon.svg` в `src-tauri/` (папки `icons/android` и `icons/ios` удалить), значок
  строки меню: `cargo tauri icon ../tray.svg --png 44 -o /tmp/tray`, затем `/tmp/tray/44x44.png` →
  `icons/tray-template.png`.

## Что проверено

С шлюзом на Rust внутри, на macOS (Apple Silicon): приложение собирается (`cargo build`), `cargo clippy` чист,
тесты проходят; тест, который запускает шлюз в процессе приложения, проверяет CI.

06.11 приложение (сборка `cargo build`) запущено со своей папкой данных (`DUOWAVE_DATA_DIR`): шлюз внутри
поднялся за 2 с, `/health` — `ok` с возможностями ПК, пульт отдаётся; занятый порт приложение назвало в журнале
(«порт 8098 занят»), а не упало. Обновление шлюза проверено целиком на временном ключе: лента → «Доступна версия» →
установка из API пульта → подпись проверена, программа заменена, прежняя — `duowave.previous`, перезапуск в том же
процессе; откат на `duowave.previous` работает, архив с неверной подписью не ставится. Шлюз собирается для Linux
x86_64 (musl, статический) и Windows x86_64 (windows-gnu, через zig).

Установщик для macOS собирается: `cargo tauri build --bundles app,dmg` — `DuoWave.app` 27 МБ и
`DuoWave_0.1.0_aarch64.dmg` 12 МБ. Обновление самого приложения проверено целиком на временном ключе и
локальной ленте (свой `--config`: версия, `identifier`, `pubkey`, `endpoints`, `dangerousInsecureTransportProtocol`):
версия 0.1.0 запущена, шлюз внутри предложил 0.2.0, установка из API пульта прошла через обновлятор Tauri —
архив скачан, подпись проверена, шлюз остановлен, приложение заменено и перезапущено, новый процесс — 0.2.0, шлюз
снова отвечает через 9 с. Второй экземпляр с тем же `identifier` не запускается (single-instance): для проверки
рядом с установленным приложением нужен свой `identifier`. Установщики для Windows и Linux соберёт CI.

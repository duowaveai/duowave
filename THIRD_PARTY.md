# Чужое в проекте: библиотеки, модели, шрифт

Код проекта — Apache-2.0, документация — CC BY 4.0. Всё ниже — чужое, со своими лицензиями. Проверено 06.11.2026;
крейты шлюза — `cargo metadata`, пакеты пульта — `pnpm licenses list --prod`.

## Шлюз (crates.io)

Проверено 06.11.2026 по `cargo metadata`: в сборке для колонки 295 пакетов, в сборке для ПК — 367, со всеми
возможностями (`silero`, `webrtc`, `livekit`) — 528. Почти все — MIT и/или Apache-2.0; остальные — BSD-2/3-Clause,
ISC, Zlib, Unicode-3.0, а корни сертификатов webpki-roots — CDLA-Permissive-2.0. Где лицензия на выбор и среди
вариантов есть LGPL (r-efi) или Unlicense (memchr и соседи), действует MIT. Ни GPL, ни «некоммерческих» лицензий.

Заметное:

- unsafe-libopus — BSD-3-Clause: libopus 1.3.1, переведённый в Rust (c2rust); © Xiph.Org и авторы Opus.
- SQLite (через rusqlite, вшит в программу) — общественное достояние.
- ring — Apache-2.0 и ISC; rustls — Apache-2.0, ISC или MIT.
- rmcp — Apache-2.0; russh — Apache-2.0; webrtc-rs — MIT или Apache-2.0; livekit — Apache-2.0.
- transcribe.cpp (крейты transcribe-cpp и transcribe-cpp-sys 0.4.1, возможность `local-asr`, сборка приложения) —
  MIT, © handy-computer; внутри — ggml (MIT, © The ggml authors) и miniz (MIT). Собирается из исходников C++ при
  сборке, вшивается в программу. Распознавание в отдельном процессе-исполнителе устроено по образцу Handy
  ([cjpais/Handy](https://github.com/cjpais/Handy), MIT, © CJ Pais): тот же способ — программа с флагом, кадры по
  stdin и stdout, конец исполнителя с концом stdin; код написан заново.
- uv (Astral) — Apache-2.0 или MIT на выбор: приложение несёт программу uv 0.13.5 рядом со своей
  (`scripts/release/fetch-uv.py`), ею ставит Python для своего голоса и голосовой лаборатории.
- MIDI-клавиатура (возможность `midi`, приложение и программа для Mac и Windows): midir — MIT; coremidi — MIT; midly —
  Unlicense; на Linux — ALSA через alsa и alsa-sys (Apache-2.0 или MIT), сама libasound — системная (LGPL-2.1,
  подключается динамически).
- Домашняя папка (`src/bus/providers/files`): image с zune-jpeg, png, image-webp и gif — картинки уменьшенными (MIT или
  Apache-2.0; zune-jpeg ещё и Zlib); lopdf — текст PDF (MIT); zip — текст документа Word (MIT); unicode-normalization
  — имена в NFC и NFD (MIT или Apache-2.0); encoding_rs — буквы RTF в Windows-1251 ((Apache-2.0 или MIT) и
  BSD-3-Clause). В приложении — tauri-plugin-dialog (Apache-2.0 или MIT) с rfd (MIT): окно выбора папки.
- «Управление экраном» на Windows и Linux (`crates/duowave-screen`, приложение): windows — MIT или Apache-2.0; x11rb —
  MIT или Apache-2.0; zbus — MIT.
- Готовые библиотеки, которые скачиваются при сборке с возможностями для ПК: ONNX Runtime (`silero`, через ort; в
  приложении — кроме Mac на Intel и Linux на x86_64) — MIT, © Microsoft; libwebrtc для LiveKit (`livekit`) — BSD-3-Clause, © The WebRTC project authors, со своими
  сторонними частями (их список — в архиве libwebrtc).

## Пульт

- Preact — MIT.
- three.js (the `three` package, the mascot's 3D body in `mascot/src/scene3d.ts`) — MIT, © 2010–2026 three.js authors.
- Шрифт Manrope (@fontsource/manrope) — SIL Open Font License 1.1.
- Шрифты Inter, Inter Tight и JetBrains Mono (@fontsource/inter, @fontsource/inter-tight, @fontsource/jetbrains-mono) —
  SIL Open Font License 1.1.
- Пружины острова голоса (`panel/src/voice/spring.ts`) переписаны на TypeScript из `DripCore/Spring.swift` проекта
  [drip](https://github.com/jrnxf/drip) — MIT, © 2026 Colby Thomas. Оттуда же взяты приёмы, а не код: окно острова
  одного размера, окно-панель, которое не делает приложение активным, «приземление» нового состояния, точка ожидания
  с расходящимся кругом, задержка нажатий на только что появившиеся кнопки.
- MCP Apps (`@modelcontextprotocol/ext-apps` 2.0.4, мост окон MCP-серверов в `panel/src/mcp-view/bridge.ts`) — MIT по
  `package.json`. Проект MCP переходит с MIT на Apache-2.0, в файле LICENSE пакета оба текста, © 2024–2025 Model
  Context Protocol a Series of LF Projects, LLC. Подробно — `panel/THIRD_PARTY.md`, «Окна MCP-серверов».
- MCP TypeScript SDK (`@modelcontextprotocol/client` и `@modelcontextprotocol/core` 2.4.0) — Apache-2.0. В клиент вшит
  `content-type` 1.0.5 — MIT, © 2015 Douglas Christopher Wilson.
- Zod 4.6.7 — MIT, © 2025 Colin McDonnell.
- Material Color Utilities (`@material/material-color-utilities` 0.3.0) — Apache-2.0, © 2021–2023 Google LLC. Пульт
  делает ею из трёх цветов темы палитру графиков и долей, для светлой и для тёмной.

## В репозитории

- `assets/silero_vad.onnx` — Silero VAD, MIT, © Silero Team (`assets/SILERO_VAD_LICENSE`).
- `assets/smart-turn-v3.2-cpu.onnx` — Smart Turn v3.2, BSD-2-Clause, © 2024–2025 Daily (`assets/SMART_TURN_LICENSE`),
  из [pipecat-ai/smart-turn-v3](https://huggingface.co/pipecat-ai/smart-turn-v3), коммит `f766f81d`.
- `crates/duowave-hearing/models/redimnet-b2.onnx` — ReDimNet B2 (веса `ptn`, VoxCeleb2), MIT, © 2024 ID R&D, Inc.
  (`crates/duowave-hearing/models/REDIMNET_LICENSE`), из [IDRnD/redimnet](https://github.com/IDRnD/redimnet), коммит
  `ce039a62`. Переведена в ONNX, веса в половинной точности. Считает её `rten` 0.28 — MIT или Apache-2.0, © Robert Knight.
- sonora 0.3.0 и её пакеты `sonora-*` (возможность `echo` в `crates/duowave-hearing`, только приложение для компьютера) —
  BSD-3-Clause, © 2011 The WebRTC Project Authors, © 2016 Arun Raghavan and contributors, © 2026 dignifiedquire. Это
  подавитель эха WebRTC (AEC3), переписанный на Rust. В пакете `sonora-aec3` файла лицензии нет, её текст — в `sonora`.
- Ничего от Яндекса: ни звуков, ни анимаций подсветки, ни прошивки, ни схем protobuf. Анимации каждый шлюз снимает у
  себя, из ответов Яндекса в журнале сессий; протокол колонки описан нами (`crates/duowave-yandex-station/proto/station-protocol.proto`).
- `crates/duowave-pc/src/touch/dexter_guide.md` — навык Dexter «Plan and execute desktop actions with Dexter-1» из
  [Steelman-Labs/dexter](https://github.com/Steelman-Labs/dexter) v0.1.4
  (`plugins/dexter/skills/plan-with-the-vla/SKILL.md`), скопирован как есть, без заголовка YAML. Apache License 2.0,
  © Steelman Labs. Его читает Мышление «Управления экраном».
- Каталог новостных лент (`gateway/src/skills/lookups/news_catalog.json`) — только названия изданий и адреса их
  RSS-лент, собраны 06.11.2026. Подсказкой служили открытые списки с лицензией CC0:
  [awesome-rss-feeds](https://github.com/plenaryapp/awesome-rss-feeds) и Wikidata (свойство P1019, «адрес
  веб-ленты»). Адреса — те, что публикуют сами издания; каждая лента проверена запросом с домашнего Mac.
  Заголовки лент шлюз читает на лету, не хранит и никуда не передаёт, кроме колонки и модели.
- The hearing core (`crates/duowave-capture`, `crates/duowave-dictation`, `crates/duowave-meetings`;
  docs/plans/hearing-core-and-apps.md) adapts code from two MIT projects. Each adapted file names its source in its
  header; the licence texts are below.
  - [Handy](https://github.com/cjpais/Handy), © 2025 CJ Pais: the clipboard paste that gives the old clipboard back
    only after the paste was read, the paste keys sent by key code, Secure Input detection
    (`crates/duowave-dictation/src/insertion/`). Its marimba, the files unchanged
    (`crates/duowave-dictation/sounds/marimba_*.wav`): «Сказать»'s two sounds as made, the dictation's start and stop
    played a fourth higher and cut short; the panel has a small MP3 copy (`panel/src/voice/sounds/`). The crate
    `handy-keys` (MIT, the same authors)
    watches the dictation key.
  - [Meetily](https://github.com/Zackriya-Solutions/meetily), © 2024 Zackriya Solutions: the ring buffer that lines up
    the microphone and the system sound, with its tests (`crates/duowave-capture`); the checkpoints of a recording
    and the six summary templates (`crates/duowave-meetings`).
  - cpal (Apache-2.0) records the microphone and the system's sound.

<details><summary>Handy — MIT License</summary>

```text
MIT License

Copyright (c) 2025 CJ Pais

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

</details>

<details><summary>Meetily — MIT License</summary>

```text
MIT License

Copyright (c) 2024 Zackriya Solutions

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

</details>

## Идеи дизайна в «Рецептах»

Встроенный пакет «Рецепты» (`packages/recipes/`: принципы вида, рецепты виджетов, примеры) пересказывает своими
словами идеи из открытых источников. Ни текста, ни кода оттуда не скопировано.

- Скилл `frontend-design` (Anthropic, [anthropics/skills](https://github.com/anthropics/skills)) — Apache-2.0: вид
  от предмета и его мира, смелость в одном месте, слова как часть дизайна.
- impeccable ([impeccable.style](https://impeccable.style)) — Apache-2.0: точность и сдержанность рабочих экранов,
  роли и смыслы цвета, продуманное каждое состояние, нижняя планка качества под любым видом.
- Web Interface Guidelines
  ([vercel-labs/web-interface-guidelines](https://github.com/vercel-labs/web-interface-guidelines)) — MIT, © 2025
  Vercel Labs: видимый фокус, всё с клавиатуры, ни одного действия только жестом, цифры одной ширины, движение на
  transform и opacity, честные загрузка и пустое состояние.
- WCAG 2.2 ([W3C](https://www.w3.org/TR/WCAG22/)) — W3C Document License, © 2020–2024 W3C: контрастность 4.5:1 и
  3:1, цвет не говорит один, цели не меньше 24 px, фокус не прячется, движение можно остановить.
- Material Color Utilities ([material-foundation](https://github.com/material-foundation/material-color-utilities))
  — Apache-2.0, © Google LLC: тоновые палитры и разница в тоне как мера контрастности. Эта же библиотека работает в
  пульте (выше, «Пульт»).
- Общие идеи о графиках и об удобстве: у каждой отметки графика есть данные, график размером со слово, сравнение с
  чем-то, видно, что делает система, всё можно вернуть, язык человека. Это общее знание, оно пересказано своими
  словами.

## Серверы распознавания и голоса (Python, ставятся отдельно)

- torch — BSD-3-Clause; numpy, scipy — BSD; librosa — ISC; transformers — Apache-2.0.
- GigaAM — MIT (Сбер, SaluteDevices).
- faster-whisper — MIT, но его PyAV несёт x264 и x265 под GPL: в образ по умолчанию не входит.
- **Piper — GPL-3.0** (piper-tts вместе с espeak-ng). Сервер голоса запускает его отдельным процессом: код GPL не
  работает внутри нашего. Образ голоса (`tts-server/Dockerfile`) несёт Piper — его исходники:
  [OHF-voice/piper1-gpl v1.8.0](https://github.com/OHF-voice/piper1-gpl) и sdist piper-tts 1.8.0 на PyPI; образ
  только с Piper — `--build-arg SILERO=0`.
- Свой голос: OmniVoice (k2-fsa) — код Apache-2.0; CosyVoice 3 (FunAudioLLM) — Apache-2.0; VoxCPM (OpenBMB) —
  Apache-2.0; VoXtream3 (herimor) — MIT, с ним llama-cpp-python, moshi, redimnet2 (PalabraAI) и RUAccent — MIT.
  Пакет voxtream сам загружает в процесс своего голоса библиотеку espeak-ng (GPL-3.0, из espeakng-loader): приложение её
  не несёт, компьютер скачивает её с PyPI. Веса — см. ниже.
- Pokka (pokka-tts, bgub) — Apache-2.0; Supertonic (supertonic, Supertone) — MIT; audio.cpp (0xShug0), библиотека для GigaEdge, — Apache-2.0. Каждый работает
  своим процессом рядом с сервером голоса; приложение их не несёт, компьютер скачивает их с PyPI и GitHub.
- «Управление экраном» (Mac с Apple silicon, Windows и Linux с видеокартой NVIDIA, по кнопке на своей странице): сервер,
  клиент экрана и MCP Dexter ([Steelman-Labs/dexter](https://github.com/Steelman-Labs/dexter) v0.1.4, коммит закреплён)
  — Apache-2.0. Его среды ставит uv по lock-файлам Dexter: torch — BSD-3-Clause, MLX (Mac) — MIT, transformers и lerobot
  — Apache-2.0; клиент — pynput (LGPL-3.0, Mac и Windows), python-xlib (LGPL-2.1, Linux), mss, windows-capture и jeepney
  (MIT). С torch для видеокарты приходят библиотеки CUDA и cuDNN, у них своя лицензия NVIDIA. Всё это компьютер
  скачивает сам с PyPI и pytorch.org, в приложение ничего из этого не входит.

## Модели

Веса скачиваются с Hugging Face и models.silero.ai по кнопке в пульте и в репозиторий не входят. Лицензия модели
решает, где её можно использовать.

Распознавание на компьютере (приложение, `ASR_PROVIDER=local`) берёт те же модели в формате GGUF — файлы, которые
публикует Handy (`handy-computer/*-gguf` на Hugging Face, ревизии и SHA-256 закреплены в
`crates/duowave-hearing/catalog/models.json`): GigaAM v4 и v3 — MIT, Parakeet TDT v3 — CC BY 4.0, Whisper — у файлов GGUF
Apache-2.0, исходные веса — MIT. Приложение их не несёт: модель скачивается при первом запуске.

| Модель | Лицензия | Дома, некоммерчески | За деньги, в облаке |
|---|---|---|---|
| GigaAM v1–v4, Multilingual, Multilingual v2 | MIT | да | да |
| Parakeet TDT 0.6B v3 (NVIDIA) | CC BY 4.0 | да, с указанием авторов | да, с указанием авторов |
| Whisper | MIT | да | да |
| Silero TTS `v4_ru`, `v5_ru`, `v5_6_ru` (silero.ai) | CC BY-NC 4.0 (MIT — только `v5_cis_base`) | да, с указанием авторов | нет |
| OmniVoice | веса CC BY-NC 4.0 (данные Emilia); токенизатор Higgs — лицензия Boson | да, с указанием авторов | нет |
| CosyVoice 3 | Apache-2.0, но на странице модели — «только для академических целей» | да | после юриста |
| VoxCPM 2 (OpenBMB) | Apache-2.0 — код и веса; карточка запрещает выдавать чужой голос за живого человека | да | да |
| VoXtream3 (herimor) | веса CC BY-NC 4.0; Mimi (Kyutai) — CC BY 4.0, словари RUAccent — MIT | да, с указанием авторов | нет |
| Pokka Mini (bgub) | Apache-2.0; русские голоса сняты с FLEURS-R (Google), английские — с VCTK (CSTR) и Hi-Fi TTS, CC BY 4.0, и с Kyutai, CC0 | да, с указанием авторов | да, с указанием авторов |
| Supertonic 3 (Supertone) | OpenRAIL-M: перечень запрещённых применений переходит к каждому, кто пользуется моделью | да | да, с тем же перечнем в условиях |
| GigaEdge TTS (Сбер) | MIT; словари `yo.dict` и `morph.dict` — CC BY-SA 4.0 | да, с указанием авторов | да, с указанием авторов |
| Dexter-1 0.8B (Steelman Labs), «Управление экраном» | Apache-2.0 | да | да |
| Piper: denis, dmitri | CC0 | да | да |
| Piper: ruslan | CC BY-NC-SA 4.0 | да, с указанием авторов | нет |
| Piper: irina | не указана (RHVoice) | лучше не брать | нет |
| Другие голоса Piper | у каждого своя — в его MODEL_CARD на Hugging Face | проверять | проверять |

Пульт показывает лицензию на карточке каждой модели и голоса.

## Указание авторов (CC BY)

- Parakeet TDT 0.6B v3 — NVIDIA, CC BY 4.0.
- Silero TTS — Silero Team (silero.ai), CC BY-NC 4.0.
- OmniVoice — k2-fsa, веса CC BY-NC 4.0.
- VoXtream3 — herimor, веса CC BY-NC 4.0; Mimi — Kyutai, CC BY 4.0.
- Pokka Mini — bgub, голоса из FLEURS-R (Google), VCTK (CSTR) и Hi-Fi TTS, CC BY 4.0.
- GigaEdge — Сбер, словари CC BY-SA 4.0.
- Piper ruslan — rhasspy/piper-voices, CC BY-NC-SA 4.0.

## Товарные знаки

«Яндекс», «Алиса» и «Яндекс Станция» — товарные знаки их владельцев. Проект с Яндексом не связан и работает с
колонками, на которых владелец сам получил root.

# Сторонние материалы пульта

## Знаки сервисов

`src/brand-icons.ts` и `src/brand-icons.css` собирает скрипт `scripts/brand-icons.mjs` из закреплённых версий
пакетов ниже. Из исходных файлов взяты только контуры, имена и цвета брендов.

### Simple Icons

- Что взято: знаки Claude, Anthropic, OpenRouter, Ollama, LM Studio, Google Gemini, DeepSeek, Mistral AI,
  Home Assistant, Notion, Todoist, Brave, Model Context Protocol, Telegram, LiveKit, Asterisk, Hugging Face, RSS
  (`icons/<slug>.svg`) и цвета их брендов (`data/simple-icons.json`).
- Версия: 16.36.0, npm-пакет `simple-icons@16.36.0`.
- Лицензия: CC0 1.0 Universal (передано в общественное достояние) —
  <https://github.com/simple-icons/simple-icons/blob/develop/LICENSE.md>.
- Сайт: <https://simpleicons.org>.

### LobeHub Icons

- Что взято: знаки OpenAI, Groq, ElevenLabs, Tavily, Exa, Microsoft, Junie, Codex и OpenCode (`icons/<name>.svg`) и
  цвета брендов Tavily, Exa, Microsoft, Junie и Codex (`icons/<name>-color.svg`).
- Версия: 1.102.0, npm-пакет `@lobehub/icons-static-svg@1.102.0`.
- Лицензия: MIT — <https://github.com/lobehub/lobe-icons>.

<!-- В npm-пакете 1.102.0 файла LICENSE нет; текст ниже — из LICENSE репозитория lobehub/lobe-icons (сверено 06.11.2026). -->

```
MIT License

Copyright (c) 2023 LobeHub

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

### Товарные знаки

Логотипы — знаки их владельцев; пульт показывает их только чтобы узнать сервис.

## Значки приложений

Значки встроенных приложений и подключений без знака бренда — `src/app-icons.ts`, его пишет `scripts/app-icons.mjs`.

### Fluent Emoji

- Что взято: плоские цветные значки (Flat) — солнце, радио, газета, монета, компас, папка, книга, тележка, календарь,
  игровой пульт, наушники, рассвет, змея, дом, робот.
- Версия: npm-пакет `@iconify-json/fluent-emoji-flat@1.2.6` (сборка набора Microsoft Fluent Emoji от Iconify).
- Лицензия: MIT — <https://github.com/microsoft/fluentui-emoji>.

<!-- Текст ниже — из LICENSE репозитория microsoft/fluentui-emoji (сверено 07.12.2026). -->

```
MIT License

Copyright (c) Microsoft Corporation.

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
SOFTWARE
```

## Окна MCP-серверов

`src/mcp-view/bridge.ts` говорит с окном сервера через мост из пакетов ниже. Сборка кладёт их в отдельный кусок
пульта, он загружается, когда открывается первое окно. Версии закреплены точно в `package.json`.

### MCP Apps

- Что взято: мост окна `AppBridge` и `PostMessageTransport` (`@modelcontextprotocol/ext-apps/app-bridge`).
- Версия: 2.0.4, npm-пакет `@modelcontextprotocol/ext-apps@2.0.4`.
- Лицензия: MIT по `package.json`. Проект MCP переходит с MIT на Apache-2.0: новый код идёт под Apache-2.0, код
  авторов, которые не дали согласия, остаётся под MIT, документация идёт под CC-BY-4.0. Оба текста лежат в файле
  LICENSE пакета, Copyright (c) 2024-2025 Model Context Protocol a Series of LF Projects, LLC —
  <https://github.com/modelcontextprotocol/ext-apps/blob/main/LICENSE>.
- Сайт: <https://github.com/modelcontextprotocol/ext-apps>.

### MCP TypeScript SDK

- Что взято: протокол и схемы сообщений MCP, на них стоит мост (`@modelcontextprotocol/client` и
  `@modelcontextprotocol/core`). В сборку клиента вшит разбор заголовка Content-Type из пакета `content-type@1.0.5`
  (MIT, Copyright (c) 2015 Douglas Christopher Wilson, <https://github.com/jshttp/content-type>).
- Версия: 2.4.0, npm-пакеты `@modelcontextprotocol/client@2.4.0` и `@modelcontextprotocol/core@2.4.0`.
- Лицензия: Apache-2.0, файл LICENSE тот же переходный, что у MCP Apps —
  <https://github.com/modelcontextprotocol/typescript-sdk/blob/main/LICENSE>.
- Сайт: <https://modelcontextprotocol.io>.

### Zod

- Что взято: проверка сообщений по схемам, её используют мост и SDK.
- Версия: 4.6.7, npm-пакет `zod@4.6.7`.
- Лицензия: MIT, Copyright (c) 2025 Colin McDonnell — <https://github.com/colinhacks/zod/blob/main/LICENSE>.
- Сайт: <https://zod.dev>.

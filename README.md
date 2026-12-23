<p align="center">
  <a href="https://duowave.ai"><img src="docs/media/readme-cover.png" alt="Your personal AI. Any model. Your rules. DuoWave’s character Deevi among Cursor, Codex, OpenClaw, Claude Code and GitHub Copilot" width="100%"></a>
</p>

<h1 align="center">DuoWave</h1>

<p align="center">
  <b>Your personal AI. Any model. Your rules.</b><br>
  Free & open-source proactive voice AI agent. It lives on your own computer, not in someone's cloud.
</p>

<p align="center">
  <a href="https://duowave.ai">duowave.ai</a> ·
  <a href="#install">Install</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="CHANGELOG.md">What's new</a>
</p>

It will know your whole life. So it should be yours. DuoWave runs on your computer with the AI you choose, does the
work, and adapts to you and your habits. It is free, and the code is open under Apache-2.0.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/desk-landing-dark.gif">
    <img src="docs/media/desk-landing-light.gif" alt="DuoWave's desk as duowave.ai shows it: “Make a widget with the bitcoin price”, Deevi thinks with Claude, and the widget appears beside the weather, timers, a snake game and a piano teacher made by voice" width="100%">
  </picture>
</p>

## What it does

- **It does the work, not just answers.** Say or type what you need. Something that takes time runs in the
  background, and DuoWave tells you when it is done.
- **A talk, not commands.** Say "let's talk" and it listens on until "that's enough". Correct it while it thinks, stop
  a job with a word and let it go on from the same step.
- **ScreenWave (Beta).** It presses and types on the screen by your command, with a model that runs on your computer: a
  Mac with Apple silicon, or Windows and Linux with an NVIDIA graphics card. It is off until you turn it on, and
  sending, paying and deleting wait for your yes.
- **Apps on request.** "Make a widget with the bitcoin price", and it is on your desk. Change it the same way, with
  words. Apps can act on time, every morning at nine or every two hours, and message you on Telegram.
- **Any AI.** Claude, ChatGPT, Gemini, DeepSeek, Mistral, Groq or OpenRouter with your own key, or a model on your
  computer through Ollama or LM Studio. Switch any time, and what it knows about you stays.
- **Your agents in one place.** Claude Code, Codex CLI, OpenCode and Factory Droid work in your git folders, each job
  on its own branch. Hermes or OpenClaw on a server of yours connect by address and key. You connect each agent once,
  then give it tasks by voice or in the panel; "every morning at 8 …" in a project starts a job on time.
- **An agent in a box of its own.** DuoWave's built-in agent plans the steps and opens the websites it needs. It works
  in a separate Linux machine on your Mac and sees only its two folders. By default it stays out of your home network
  and asks before it runs a command.
- **One key, any program.** Hold a key, speak, and your words are typed where the cursor is. On a Mac a small pill at
  the notch shows what it heard and the whole answer.
- **Works with the apps you already use.** Any MCP server becomes a tool of the AI you chose: mail, a calendar,
  notes, Home Assistant. Every tool is off until you turn it on.
- **It speaks first.** Every morning it looks at what you were busy with and puts one thing to do today into your
  chat, with a line on why now.
- **It remembers, and you see what.** People, pets, rooms and who is who: every entry is in front of you and can be
  undone. Ask about the past: "what did the agent find yesterday?"
- **You decide what leaves home.** For each ability you choose who handles it: your own computer or a cloud AI. A cloud
  AI gets the text of a request, not the sound. With a model on your computer, nothing leaves.

<p align="center">
  <img src="docs/media/tasks-landing.gif" alt="The cards from duowave.ai, “Say what you need”: on a phone DuoWave books two seats at the cinema, plans four days in Lisbon, watches the price of headphones and writes down a call, and before each step that matters it asks; then the Proactive card, where at 9:00 it tells you the weather and your day without being asked" width="100%">
</p>

### Not there yet

On Windows and Linux ScreenWave needs an NVIDIA graphics card. It is new there, so tell us in
[issues](https://github.com/duowaveai/duowave/issues) how it goes on your computer. The built-in agent runs on a Mac;
Windows and Linux are planned. The Android app is an early version from
[duowave.ai/download](https://duowave.ai/download); Google Play and the iPhone app are coming.

## Install

### The app for your computer

The gateway is inside and the panel is in its window, so the computer needs neither Docker nor a server. These links
always give the newest version:

| System | Download |
|---|---|
| macOS, Apple Silicon | [DuoWave-macos-apple-silicon.dmg](https://github.com/duowaveai/duowave/releases/latest/download/DuoWave-macos-apple-silicon.dmg) |
| macOS, Intel | [DuoWave-macos-intel.dmg](https://github.com/duowaveai/duowave/releases/latest/download/DuoWave-macos-intel.dmg) |
| Windows | [DuoWave-windows.exe](https://github.com/duowaveai/duowave/releases/latest/download/DuoWave-windows.exe) |
| Linux, x86_64 | [DuoWave-linux-x86_64.AppImage](https://github.com/duowaveai/duowave/releases/latest/download/DuoWave-linux-x86_64.AppImage) |
| Linux, ARM | [DuoWave-linux-arm.AppImage](https://github.com/duowaveai/duowave/releases/latest/download/DuoWave-linux-arm.AppImage) |

The `.deb` and `.rpm` packages and an `.msi` for Windows are in the
[latest release](https://github.com/duowaveai/duowave/releases/latest), and [duowave.ai/download](https://duowave.ai/download)
has it all on one page.

The first steps set it up on the computer, no speaker needed. The Mac app is signed and notarized by Apple. The Windows
installer is not signed by Microsoft yet, so Windows asks you to confirm the first start.

DuoWave itself needs about 200 MB of RAM. Speech recognition and voices on the computer take 2–4 GB more, your own
voice from a recording 3–8 GB.

### Other ways

- **Docker** on a home server, a NAS or a Raspberry Pi 4 or 5: `git clone https://github.com/duowaveai/duowave && cd
  duowave && docker compose up -d`. The panel opens on port 7780; the settings are at the top of
  [compose.yaml](compose.yaml).
- **Home Assistant add-on:** [deploy/home-assistant](deploy/home-assistant) (in Russian).
- **A Linux service** without Docker: [deploy/linux](deploy/linux) (in Russian).
- **A smart speaker in the room.** DuoWave listens and speaks through the Yandex Station family once the community
  has opened it up with root. DuoWave does not provide root and is not affiliated with Yandex. How to install it and
  how to undo it: [README.ru.md](README.ru.md#поставить) (in Russian).
- **From source:** Rust, Node.js 26 and pnpm 11.

  ```sh
  pnpm install && pnpm --filter panel build
  cargo build -p duowave --release
  target/release/duowave serve
  ```

## Updates

The panel tells you about a new version, and it installs with one button. Every release is signed, and DuoWave checks
the signature before it installs. In Docker: `docker compose pull && docker compose up -d`.

## For developers

- How it is built: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- Apps, characters and themes: [docs/plugins/AUTHORING.md](docs/plugins/AUTHORING.md) (in Russian).
- How to propose changes: [CONTRIBUTING.md](CONTRIBUTING.md) (in Russian).

## License

The code is under [Apache-2.0](LICENSE), the documentation under [CC BY 4.0](docs/LICENSE). The home version is
complete and free. Third-party libraries and models keep their own licences, and some are for non-commercial use only:
[THIRD_PARTY.md](THIRD_PARTY.md). The code's licence does not cover the name DuoWave and its mark:
[TRADEMARKS.md](TRADEMARKS.md).

## Community

- Bugs and ideas: [issues](https://github.com/duowaveai/duowave/issues). Report vulnerabilities by
  [SECURITY.md](SECURITY.md), not in issues.
- News: [Telegram](https://t.me/+NhXi1k_GYH00YWE1) · [X](https://x.com/duowaveai) ·
  [YouTube](https://www.youtube.com/@duowaveai) · [Threads](https://www.threads.com/@duowaveai) ·
  [Instagram](https://www.instagram.com/duowaveai/) · [TikTok](https://www.tiktok.com/@duowaveai)
- Questions: the [Telegram chat](https://t.me/+3HQjqPeBP0xkZThl).

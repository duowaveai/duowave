# What the speaker can do: for plugins

The speaker is a Yandex Station Lite 2. It listens, speaks in Alice's voice and plays from a link (`audio_play`).
Everything else is decided by the gateway: the router, “Thinking” («Мышление»), skills, plugins.

## Capabilities (routes)

A plugin's phrase serves one capability (`capability`): `radio`, `music`, `tales`, `weather`, `news`, `games`,
`smart_home`… Then that capability's route (“ours” or Yandex) and the person's permission (`use:radio`) apply.
Without a capability, the general `plugins` applies (guests do not have it). Control of the speaker (volume, the
player, timers, alarms, "do not disturb", Bluetooth, calls) is never given to a plugin.

## Player

- `play` is a queue: «дальше» ("next") and «назад» ("back") page through it with a built-in skill; «пауза» ("pause")
  and «стоп» ("stop") are built in too.
- `format`: `HLS` for an `.m3u8` playlist, `MP3` for a stream of any other codec (as Yandex does).
- `type`: `FmRadio` (live radio, no seeking), `Track`, `FairyTale`, `AudioBook`.
- A package file is a `path` from `assets/`: the speaker takes it from the gateway's `/media/packages/<id>/…`.
- A family file is `content` (`music/Альбом/1.mp3`, permission `content:music` or `content:tales`): the speaker
  takes it from the gateway's `/media/…`. The app's own sound is `stream`: the gateway relays it from the app's
  `/stream/…`.

## Checked 07.11.2026

| What | Result |
|---|---|
| «Хит FM», https MP3 | plays |
| «Студия 21», HLS | plays |
| «Радио Джаз», http | silent, no error |
| «Радио Джаз», https, main.hostingradio.ru | silent over https too |
| «Радио Рекорд», AAC | does not play |

The gateway writes the speaker's answers to the request's journal ("the speaker started playing", "silent for 5 s")
and to the plugin's journal (`plugin_journal`), and sends the plugin `player.started`, `player.silent`,
`player.failed`.

## Memory

The gateway on the speaker: 238 MB in total, ~137 free, no swap. The plugins' budget is the free memory minus a
40 MB reserve; each enabled plugin takes its own `budget.memoryMb`. If it does not fit, it will not be enabled.

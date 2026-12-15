# The agent's machines

The built-in agent on a Mac runs in its own Linux machine (docs/plans/own-agent/home-agent.md, decisions 12–14 and
stage 1). This folder builds the machines, the boxes: a Linux kernel of our own, shared, and each box's disk, pinned.
The desktop app downloads the chosen box's file, checks it and starts the machine with Virtualization.framework
(crates/duowave-pc/src/own_agent). Two boxes today: `hermes`, the default, and `light`, FreeHand behind a small door
(docs/plans/own-agent/light-box.md).

## What is in it

- `kernel/`: Linux 6.18 LTS from kernel.org (checked by its sha256), the architecture's defconfig and
  `kernel.config` over it, all built in: no modules, no initramfs. One kernel for every box.
- `<box>/`: one folder per box, each with its `Dockerfile`, `VERSION` and `box.json` (`{"box", "agent"}`, also in the
  machine as `/duowave/box.json`). The Dockerfile has four stages:
  - `machine`: the agent's files with `socat` and `iproute2`, our `init` and `control`, and the image's environment
    written down (`/duowave/image.env`). `ARG AGENT_SOURCE` and `ARG AGENT_VERSION` name the agent.
  - `container`: the same files as a container beside a gateway in Docker (below, «As a container»).
  - `disk`: the machine's files in one ext4 image of 8 GB (sparse), compressed with zstd.
  - `box`: the kernel (the build context `kernel`) and the disk.
- `hermes/`: Hermes's image (`nousresearch/hermes-agent`, pinned by its digest), without what the machine never uses
  (docs/plans/own-agent/hermes-slim.md).
- `light/`: Debian with Python and FreeHand, `door.py` (FreeHand behind an OpenAI-compatible chat) and `start`.
- `init`: the machine's first process. It mounts what Linux needs and the folders DuoWave shares, copies DuoWave's
  settings into `/etc/duowave` (and `/etc/hermes` for Hermes), opens the line to DuoWave over vsock and keeps the
  agent running: the box's `/duowave/start`, else Hermes.
- `control`: DuoWave's word to the machine: `stop`, `restart`, `time <unix seconds>`, `ping`, `stats` (its memory and
  its own disk, for the panel's «Память и диск машины»), `box`, `state`; in a container also `start` and `kill`.
- `build.sh <box>`: builds the kernel and the box for this processor (or the one named) and packs
  `duowave-agent-box-<version>-<arch>.tar` for `hermes`, `duowave-agent-box-<box>-<version>-<arch>.tar` for another
  (`box.json`, `kernel`, `disk.img.zst`) with its `.sha256`.
- `<box>/VERSION`: the box's own number. A new agent, kernel or init is a new number of every box it is in.

## The machine's line

The machine has no network card. Everything goes over vsock (the Mac is CID 2):

| Port | Way | What |
| --- | --- | --- |
| 7781 | machine → DuoWave | the model door (`/v1/chat/completions`, `/v1/models`) and the home line (`/mcp/home`) |
| 3128 | machine → DuoWave | the internet, as an HTTP proxy; the home network, the stations and the gateway are refused |
| 8642 | DuoWave → machine | the agent's API server (Hermes's own, or the light box's door) |
| 1024 | DuoWave → machine | `stop`, `restart`, `time`, `ping`, `stats` |

Inside the machine the relays listen on 127.0.0.1, so Hermes's settings name plain local addresses. No key of an
outside service is in the machine: DuoWave puts the key on each request on its way out.

## Shared folders

| Tag | On the Mac | In the machine |
| --- | --- | --- |
| `hermes-home` | the box's home folder (`DATA_DIR/agent/hermes/home` for Hermes) | `/opt/data` (the agent's home) |
| `agent-folder` | `~/DuoWave/Agent` | `/opt/data/DuoWave/Agent` |
| `projects-folder` | `~/DuoWave/Projects` | `/opt/data/DuoWave/Projects` |
| `duowave-policy` | `DATA_DIR/agent/policy` | read-only, copied into `/etc/duowave` (and `/etc/hermes`, Hermes's managed scope) |

## As a container

On a server whose gateway runs in Docker the same box runs as a container beside it, on the same contract
(deploy/server/agent.yaml, docs/plans/self-host.md stage 1). The gateway (`AGENT_MACHINE=container`) never gets the
Docker socket: Docker starts the container, and the gateway turns its agent on and off with the control word.

- `DUOWAVE_MACHINE=container` (the `container` stage sets it): `init` mounts nothing and keeps `/etc/resolv.conf`, the
  folders come from Docker, `HERMES_UID` and `HERMES_GID` from the environment.
- The line is TCP on an internal network with no way out. Inside, the relays still listen on 127.0.0.1:7781 and :3128
  and go to the gateway (`DUOWAVE_HUB`) on 7791 and 3128: 7781 is the gateway's link port on Linux. The agent's API
  (8642) and the control word (1024) listen on the container's own addresses. `control` answers the gateway only, by
  its address.
- The container stays up; its agent runs only after `start` and until `stop` (`/run/duowave/want`). DuoWave's settings
  are copied from the read-only `/duowave/policy` at each start.
- `stats` counts the container's memory by its cgroup.
- The box is chosen where the container is built (`AGENT_BOX`); the gateway takes the box the container names.

```bash
docker compose -f compose.yaml -f deploy/server/agent.yaml build agent
```

## Build here

Needs Docker with BuildKit, about 15 GB free, and some time: the kernel builds from source.

```bash
agent-box/build.sh hermes
```

```bash
agent-box/build.sh light
```

## Release

1. Raise the box's `VERSION` when anything in it changed (the kernel, `init` or `control`: every box's).
2. The owner pushes a tag: `agent-box-<n>` for `hermes`, `agent-box-<box>-<n>` for another. The workflow
   `.github/workflows/agent-box.yml` checks the number against the box's `VERSION`, builds both processors and puts
   the files into that tag's release.
3. The sizes and sha256 of both files go into `crates/duowave-pc/src/own_agent/release.rs`, under the box.

A release carries the Linux kernel (GPL-2.0): its source is the kernel.org tarball named in the `Dockerfile`, and the
config is `kernel.config` over the defconfig (`kernel.config` from the build is in the `raw-<arch>` folder). Hermes is
MIT, © Nous Research; FreeHand is MIT, © Microsoft.

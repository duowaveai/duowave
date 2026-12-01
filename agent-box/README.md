# The agent's machine

The built-in agent on a Mac runs in its own Linux machine (docs/plans/own-agent/home-agent.md, decisions 12–14 and
stage 1). This folder builds that machine: a Linux kernel of our own and a disk made from Hermes's own image, both
pinned. The desktop app downloads the file, checks it and starts the machine with Virtualization.framework
(crates/duowave-pc/src/own_agent).

## What is in it

- `Dockerfile`: three stages.
  - `kernel`: Linux 6.18 LTS from kernel.org (checked by its sha256), the architecture's defconfig and
    `kernel.config` over it, all built in: no modules, no initramfs.
  - `machine`: Hermes's image (`nousresearch/hermes-agent`, pinned by its digest) with `socat` and `iproute2`, our
    `init` and `control`, and the image's environment written down (`/duowave/image.env`).
  - `disk`: the machine's files in one ext4 image of 8 GB (sparse), compressed with zstd.
- `init`: the machine's first process. It mounts what Linux needs and the folders DuoWave shares, opens the line to
  DuoWave over vsock and keeps Hermes running.
- `control`: DuoWave's word to the machine: `stop`, `restart`, `time <unix seconds>`, `ping`, `stats` (its memory and
  its own disk, for the panel's «Память и диск машины»).
- `build.sh`: builds for this processor (or the one named) and packs
  `duowave-agent-box-<version>-<aarch64|x86_64>.tar` (`box.json`, `kernel`, `disk.img.zst`) with its `.sha256`.
- `VERSION`: the machine's own number. A new Hermes, kernel or init is a new number.

## The machine's line

The machine has no network card. Everything goes over vsock (the Mac is CID 2):

| Port | Way | What |
| --- | --- | --- |
| 7781 | machine → DuoWave | the model door (`/v1/chat/completions`, `/v1/models`) and the home line (`/mcp/home`) |
| 3128 | machine → DuoWave | the internet, as an HTTP proxy; the home network, the stations and the gateway are refused |
| 8642 | DuoWave → machine | Hermes's API server |
| 1024 | DuoWave → machine | `stop`, `restart`, `time`, `ping`, `stats` |

Inside the machine the relays listen on 127.0.0.1, so Hermes's settings name plain local addresses. No key of an
outside service is in the machine: DuoWave puts the key on each request on its way out.

## Shared folders

| Tag | On the Mac | In the machine |
| --- | --- | --- |
| `hermes-home` | `DATA_DIR/agent/hermes/home` | `/opt/data` (Hermes's home) |
| `agent-folder` | `~/DuoWave/Agent` | `/opt/data/DuoWave/Agent` |
| `projects-folder` | `~/DuoWave/Projects` | `/opt/data/DuoWave/Projects` |
| `duowave-policy` | `DATA_DIR/agent/policy` | read-only, copied into `/etc/hermes` (Hermes's managed scope) |

## Build here

Needs Docker with BuildKit, about 15 GB free, and some time: the kernel builds from source.

```bash
agent-box/build.sh
```

## Release

1. Raise `VERSION` when anything here changed.
2. The owner pushes a tag `agent-box-<VERSION>`. The workflow `.github/workflows/agent-box.yml` builds both
   processors and puts the files into that tag's release.
3. The sha256 of both files go into `crates/duowave-pc/src/own_agent/release.rs`, with the release's address.

A release carries the Linux kernel (GPL-2.0): its source is the kernel.org tarball named in the `Dockerfile`, and the
config is `kernel.config` over the defconfig (`kernel.config` from the build is in the `raw-<arch>` folder). Hermes is
MIT, © Nous Research.

# syntax=docker/dockerfile:1
# The box «light» (docs/plans/own-agent/light-box.md): the same machine and line as the box «hermes», with FreeHand
# (github.com/microsoft/FreeHand, MIT) behind a small OpenAI-compatible door (`door.py`) instead of Hermes. Its kernel is
# agent-box/kernel's, given as the build context `kernel`. Built from agent-box/ so the shared init and control come
# along (`agent-box/build.sh light`):
#
#   docker buildx build --platform linux/arm64 -f agent-box/light/Dockerfile --build-context kernel=<kernel dir> \
#       --target box --output type=local,dest=dist/raw agent-box

# FreeHand, pinned to a commit of its main branch (04.12.2026): it changes every day, so a newer one is a new box number.
ARG AGENT_VERSION=freehand-024c3fa4
ARG AGENT_SOURCE=https://github.com/microsoft/FreeHand/archive/024c3fa41d5a5ea46b91c17c9b777a5a645e5fc0.tar.gz
# The same Debian as Hermes's image (agent-box/hermes/Dockerfile).
ARG DEBIAN=debian:trixie-20261020@sha256:4c25275446ca371766b8b093c696782eabce06263fccacb8d5d813b3dc44b308
# Builds the line's program only (the stage `line-build`).
ARG RUST=rust:1.90-bookworm

# ---------- The machine's files: Debian, Python, FreeHand, the line to DuoWave, our first process ----------
FROM ${DEBIAN} AS machine
ARG AGENT_SOURCE
# The agent installs what it needs with apt and pip, and no question may stop it: there is no one to answer.
ENV DEBIAN_FRONTEND=noninteractive PIP_DISABLE_PIP_VERSION_CHECK=1
# What FreeHand's commands need first; the model installs the rest (the box's sites are open, light-box.md). ffmpeg is
# here because the skill `duowave-media` counts on it: installed by the agent it takes over a minute, and goes with each
# new machine. A font with Cyrillic for the words on a film comes with it (fonts-dejavu-core).
RUN apt-get -o Acquire::Retries=3 update && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends \
        python3 python3-venv bash git curl ca-certificates socat iproute2 procps ffmpeg && \
    rm -rf /var/lib/apt/lists/* && \
    ffmpeg -hide_banner -version | head -n 1
RUN python3 -m venv /opt/freehand && \
    /opt/freehand/bin/pip install --no-cache-dir \
        "${AGENT_SOURCE}" && \
    ln -s /opt/freehand/bin/freehand /usr/local/bin/freehand && \
    freehand --version
COPY --chmod=0644 light/box.json /duowave/box.json
COPY --chmod=0755 init /duowave/init
COPY --chmod=0755 control /duowave/control
COPY --chmod=0755 light/start /duowave/start
COPY --chmod=0755 light/door.py /duowave/door.py
RUN mkdir -p /opt/data && \
    env | grep -v -E '^(HOSTNAME|HOME|PWD|SHLVL|OLDPWD|TERM|_)=' | sort | \
    python3 -c "import shlex, sys; [print('export ' + k + '=' + shlex.quote(v)) for k, v in (line.rstrip('\n').split('=', 1) for line in sys.stdin if '=' in line)]" \
    > /duowave/image.env

# ---------- Or the same files as a container beside a gateway in Docker (deploy/server/agent.yaml) ----------
# The same init and control, in their container mode (agent-box/init): Docker gives the mounts and the internal
# network. Not part of the release's file: build.sh takes `--target box`.
FROM machine AS container
ENV DUOWAVE_MACHINE=container
STOPSIGNAL SIGTERM
ENTRYPOINT ["/duowave/init"]
CMD []

# ---------- Or as a container in a machine another system keeps, with no network at all (WSL container, Windows) ----------
# docs/plans/own-agent/agent-on-windows-linux.md: the line to DuoWave is the input and output of /duowave/line, which
# DuoWave starts here. The release's file `…-image.tar` carries this stage (`build.sh`). The program's crate is
# crates/duowave-line, given as the build context `line-crate` with the repository's Cargo.lock.
FROM ${RUST} AS line-build
WORKDIR /build
COPY --from=line-crate . ./
RUN cargo build --release --bin duowave-line

FROM machine AS line
COPY --from=line-build --chmod=0755 /build/target/release/duowave-line /duowave/line
ENV DUOWAVE_MACHINE=line
STOPSIGNAL SIGTERM
ENTRYPOINT ["/duowave/init"]
CMD []

# ---------- The disk: the machine's files in one ext4 image, compressed ----------
FROM ${DEBIAN} AS disk
ARG DISK_SIZE=8G
RUN apt-get -o Acquire::Retries=3 update && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends e2fsprogs zstd && \
    rm -rf /var/lib/apt/lists/*
RUN --mount=type=bind,from=machine,source=/,target=/rootfs \
    mkdir /out && \
    truncate -s "${DISK_SIZE}" /out/disk.img && \
    mkfs.ext4 -q -F -L duowave-agent -d /rootfs /out/disk.img && \
    zstd -q -12 -T0 --rm /out/disk.img -o /out/disk.img.zst

FROM scratch AS box
COPY --from=kernel kernel kernel.config /
COPY --from=disk /out/ /

# syntax=docker/dockerfile:1
# The box «hermes» (docs/plans/own-agent/home-agent.md, stage 1): the agent's machine on a Mac with a disk made from
# Hermes's own image, pinned. Its kernel is agent-box/kernel's, given as the build context `kernel`. `agent-box/build.sh
# hermes` builds both for this processor and packs them into the file a release carries; the desktop app downloads it,
# checks it and starts the machine (crates/duowave-pc/src/own_agent). Built from agent-box/ so the shared init and
# control come along:
#
#   docker buildx build --platform linux/arm64 -f agent-box/hermes/Dockerfile --build-context kernel=<kernel dir> \
#       --target box --output type=local,dest=dist/raw agent-box

# Hermes v0.23.5, «stable» since 28.11.2026: the multi-arch index digest (amd64 and arm64).
ARG AGENT_VERSION=0.23.5
ARG AGENT_SOURCE=nousresearch/hermes-agent@sha256:bc79a80fc9cb97521f4380c5d5b2ad88e2469e50fc1d5027339bbb42cc206854
# The same Debian as Hermes's own image.
ARG DEBIAN=debian:trixie-20261020@sha256:4c25275446ca371766b8b093c696782eabce06263fccacb8d5d813b3dc44b308
# Builds the line's program only (the stage `line-build`).
ARG RUST=rust:1.90-bookworm

# ---------- The machine's files: Hermes's image, the line to DuoWave, our first process ----------
FROM ${AGENT_SOURCE} AS machine
USER root
# socat carries the line over vsock (no network card in the machine); `ip` brings the loopback up.
RUN apt-get -o Acquire::Retries=3 update && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends socat iproute2 && \
    rm -rf /var/lib/apt/lists/*
# What the machine never uses (docs/plans/own-agent/hermes-slim.md): Hermes's desktop app, the iMessage platform
# (DuoWave is the front), and docker-cli (no Docker in the machine). uv's cache stays: the venv's files are hard links
# into it, so it would free only 25 MB. The disk is made from this stage's files, so removing them here is enough.
RUN rm -rf /opt/hermes/apps/desktop /opt/hermes/plugins/platforms/photon && \
    dpkg --purge docker-cli && \
    ! command -v docker
COPY --chmod=0644 hermes/box.json /duowave/box.json
COPY --chmod=0755 init /duowave/init
COPY --chmod=0755 control /duowave/control
# The image's environment, as a container would get it: the machine has no container runtime to give it.
RUN env | grep -v -E '^(HOSTNAME|HOME|PWD|SHLVL|OLDPWD|TERM|_)=' | sort | \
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
# A bind mount of the stage keeps every file's owner and mode as they are.
RUN --mount=type=bind,from=machine,source=/,target=/rootfs \
    mkdir /out && \
    truncate -s "${DISK_SIZE}" /out/disk.img && \
    mkfs.ext4 -q -F -L duowave-agent -d /rootfs /out/disk.img && \
    zstd -q -12 -T0 --rm /out/disk.img -o /out/disk.img.zst

FROM scratch AS box
COPY --from=kernel kernel kernel.config /
COPY --from=disk /out/ /

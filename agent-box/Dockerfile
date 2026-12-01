# syntax=docker/dockerfile:1
# The agent's machine on a Mac (docs/plans/own-agent/home-agent.md, stage 1): a Linux kernel of our own and a disk
# made from Hermes's own image, both pinned. `agent-box/build.sh` builds them for this processor and packs them into
# the file a release carries; the desktop app downloads it, checks it and starts the machine (crates/duowave-pc/src/
# own_agent).
#
#   docker buildx build --platform linux/arm64 --target box --output type=local,dest=dist/raw agent-box

# Hermes v0.23.5, «stable» since 28.11.2026: the multi-arch index digest (amd64 and arm64).
ARG HERMES_VERSION=0.23.5
ARG HERMES_IMAGE=nousresearch/hermes-agent@sha256:bc79a80fc9cb97521f4380c5d5b2ad88e2469e50fc1d5027339bbb42cc206854
# The same Debian as Hermes's own image.
ARG DEBIAN=debian:trixie-20261020@sha256:4c25275446ca371766b8b093c696782eabce06263fccacb8d5d813b3dc44b308

# ---------- The kernel: the long-term 6.18, its defconfig and what the machine needs, all built in ----------
FROM ${DEBIAN} AS kernel
ARG KERNEL_VERSION=6.18.65
ARG KERNEL_SHA256=c92606f956f09dc50b5a0e2af9e86763fce27ada1647de97f8d1ac8cfc95801d
ARG TARGETARCH
RUN apt-get -o Acquire::Retries=3 update && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends \
        build-essential bc bison flex libssl-dev libelf-dev cpio xz-utils curl ca-certificates python3 && \
    rm -rf /var/lib/apt/lists/*
WORKDIR /build
RUN curl -fsSL --retry 3 -o linux.tar.xz \
        "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-${KERNEL_VERSION}.tar.xz" && \
    echo "${KERNEL_SHA256}  linux.tar.xz" | sha256sum -c - && \
    tar -xJf linux.tar.xz && rm linux.tar.xz
COPY kernel.config /build/kernel.config
RUN set -eu; \
    cd "linux-${KERNEL_VERSION}"; \
    case "${TARGETARCH}" in \
        arm64) arch=arm64; target=Image; image=arch/arm64/boot/Image; defconfig=defconfig ;; \
        amd64) arch=x86_64; target=bzImage; image=arch/x86/boot/bzImage; defconfig=x86_64_defconfig ;; \
        *) echo "no kernel for ${TARGETARCH}" >&2; exit 1 ;; \
    esac; \
    make ARCH="$arch" "$defconfig"; \
    scripts/kconfig/merge_config.sh -m .config /build/kernel.config; \
    make ARCH="$arch" olddefconfig; \
    missing=""; \
    for option in $(grep -E '^CONFIG_[A-Z0-9_]+=y' /build/kernel.config | cut -d= -f1); do \
        grep -qx "${option}=y" .config || missing="$missing $option"; \
    done; \
    if [ -n "$missing" ]; then echo "not built in:$missing" >&2; exit 1; fi; \
    make ARCH="$arch" -j"$(nproc)" "$target"; \
    mkdir /out; \
    cp "$image" /out/kernel; \
    cp .config /out/kernel.config

# ---------- The machine's files: Hermes's image, the line to DuoWave, our first process ----------
FROM ${HERMES_IMAGE} AS machine
USER root
# socat carries the line over vsock (no network card in the machine); `ip` brings the loopback up.
RUN apt-get -o Acquire::Retries=3 update && \
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends socat iproute2 && \
    rm -rf /var/lib/apt/lists/*
COPY --chmod=0755 init /duowave/init
COPY --chmod=0755 control /duowave/control
# The image's environment, as a container would get it: the machine has no container runtime to give it.
RUN env | grep -v -E '^(HOSTNAME|HOME|PWD|SHLVL|OLDPWD|TERM|_)=' | sort | \
    python3 -c "import shlex, sys; [print('export ' + k + '=' + shlex.quote(v)) for k, v in (line.rstrip('\n').split('=', 1) for line in sys.stdin if '=' in line)]" \
    > /duowave/image.env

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
COPY --from=kernel /out/ /
COPY --from=disk /out/ /

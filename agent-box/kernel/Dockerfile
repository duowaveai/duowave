# syntax=docker/dockerfile:1
# The agent machines' kernel (agent-box/README.md): Linux 6.18 LTS from kernel.org, the architecture's defconfig and
# `kernel.config` over it, all built in. One kernel for every box; `agent-box/build.sh` builds it once and gives it to the
# box's own Dockerfile as the build context `kernel`.
#
#   docker buildx build --platform linux/arm64 --target out --output type=local,dest=dist/kernel-aarch64 agent-box/kernel

# The same Debian as Hermes's image.
ARG DEBIAN=debian:trixie-20261020@sha256:4c25275446ca371766b8b093c696782eabce06263fccacb8d5d813b3dc44b308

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
COPY kernel.config kernel.x86_64.config /build/
RUN set -eu; \
    cd "linux-${KERNEL_VERSION}"; \
    case "${TARGETARCH}" in \
        arm64) arch=arm64; target=Image; image=arch/arm64/boot/Image; defconfig=defconfig ;; \
        amd64) arch=x86_64; target=bzImage; image=arch/x86/boot/bzImage; defconfig=x86_64_defconfig; \
            cat /build/kernel.x86_64.config >> /build/kernel.config ;; \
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

FROM scratch AS out
COPY --from=kernel /out/ /

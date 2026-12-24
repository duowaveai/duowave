#!/usr/bin/env bash
# Builds one agent box for this processor (or the one named) and packs it into the files a release carries:
#
#   agent-box/build.sh <hermes|light> [arm64|amd64] [out-dir] [disk|image|both]
#
# One box has two forms: `disk`, a machine DuoWave boots itself (a Mac, Linux), and `image`, a container in a machine
# the system keeps (WSL container on Windows). Without the last word both are built.
#
# The kernel (agent-box/kernel) is built first and given to the box's Dockerfile as the build context `kernel`; Docker's
# cache keeps it between boxes. Out: duowave-agent-box-<number>-<arch>.tar for the box «hermes» (its old name: the
# releases `agent-box-<n>`), duowave-agent-box-<box>-<number>-<arch>.tar for any other (the releases
# `agent-box-<box>-<n>`), each with box.json, kernel, disk.img.zst, and its .sha256. The other form's name ends with
# `-image`, with box.json and image.tar.zst inside: the image as `docker save` writes it. Needs Docker with BuildKit,
# and zstd for the image. The desktop app checks the file's sha256 against crates/duowave-pc/src/own_agent/boxes.rs.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
box="${1:-}"
if [ -z "$box" ] || [ ! -f "$here/$box/Dockerfile" ] || [ ! -f "$here/$box/VERSION" ]; then
    echo "usage: agent-box/build.sh <box> [arm64|amd64] [out-dir] [disk|image|both]; boxes: $(cd "$here" && ls -d */VERSION | cut -d/ -f1 | tr '\n' ' ')" >&2
    exit 1
fi
version="$(tr -d '[:space:]' < "$here/$box/VERSION")"
platform="${2:-}"
if [ -z "$platform" ]; then
    case "$(uname -m)" in
        arm64 | aarch64) platform=arm64 ;;
        x86_64 | amd64) platform=amd64 ;;
        *) echo "no machine for $(uname -m)" >&2; exit 1 ;;
    esac
fi
case "$platform" in
    arm64) arch=aarch64 ;;
    amd64) arch=x86_64 ;;
    *) echo "arm64 or amd64, not $platform" >&2; exit 1 ;;
esac
out="${3:-$here/dist}"
form="${4:-both}"
case "$form" in
    disk | image | both) ;;
    *) echo "disk, image or both, not $form" >&2; exit 1 ;;
esac
if [ "$box" = hermes ]; then
    name="duowave-agent-box-$version-$arch"
else
    name="duowave-agent-box-$box-$version-$arch"
fi
mkdir -p "$out"
out="$(cd "$out" && pwd)"

arg() { sed -n "s/^ARG $1=//p" "$2" | head -1; }
sum() { shasum -a 256 "$1" | cut -d' ' -f1; }

# box.json in the folder $1: what every form says, and the parts given as name, version, file, size.
describe() {
    dir="$1"
    shift
    python3 - "$dir" "$box" "$version" "$arch" "$here/$box/box.json" "$(arg AGENT_SOURCE "$here/$box/Dockerfile")" \
        "$(arg AGENT_VERSION "$here/$box/Dockerfile")" "$@" <<'PY'
import hashlib, json, pathlib, sys
dir, box, version, arch, words, source, agent_version, *parts = sys.argv[1:]
info = {
    "box": box,
    "version": version,
    "arch": arch,
    "agent": {"name": json.load(open(words))["agent"], "source": source, "version": agent_version},
}
for name, part_version, file, size in zip(*[iter(parts)] * 4):
    with open(pathlib.Path(dir) / file, "rb") as part:
        info[name] = {"file": file, "sha256": hashlib.file_digest(part, "sha256").hexdigest()}
    if part_version:
        info[name]["version"] = part_version
    if size:
        info[name]["size"] = size
json.dump(info, open(pathlib.Path(dir) / "box.json", "w"), indent=2)
PY
}

# The release's file $1 from the folder $2. Plain entries only: a Mac's tar would add `._…` files and pax headers for
# the files' extended attributes.
pack() {
    file="$1"
    from="$2"
    shift 2
    COPYFILE_DISABLE=1 tar --format ustar -C "$from" -cf "$out/$file" "$@"
    ( cd "$out" && shasum -a 256 "$file" > "$file.sha256" )
    ls -l "$out/$file"
    cat "$out/$file.sha256"
}

# Docker writes an image to a file only with the containerd store, which Docker Desktop has and GitHub's runners do not
# (Docker 28). There a builder of our own, in a container, does all the work, so that both forms share one cache.
if [ "$form" != disk ]; then
    case "$(docker info --format '{{.DriverStatus}}')" in
        *containerd*) ;;
        *)
            docker buildx inspect duowave-agent-box > /dev/null 2>&1 \
                || docker buildx create --name duowave-agent-box --driver docker-container > /dev/null
            export BUILDX_BUILDER=duowave-agent-box
            ;;
    esac
fi

if [ "$form" != image ]; then
    kernel="$out/kernel-$arch"
    raw="$out/raw-$box-$arch"
    rm -rf "$kernel" "$raw"
    mkdir -p "$kernel" "$raw"
    docker buildx build --platform "linux/$platform" --target out --output "type=local,dest=$kernel" "$here/kernel"
    docker buildx build --platform "linux/$platform" -f "$here/$box/Dockerfile" --build-context "kernel=$kernel" \
        --target box --output "type=local,dest=$raw" "$here"
    describe "$raw" \
        kernel "$(arg KERNEL_VERSION "$here/kernel/Dockerfile")" kernel "" \
        disk "" disk.img.zst "$(arg DISK_SIZE "$here/$box/Dockerfile")"
    pack "$name.tar" "$raw" box.json kernel disk.img.zst
fi

if [ "$form" != disk ]; then
    raw="$out/raw-$box-$arch-image"
    line="$out/line"
    rm -rf "$raw" "$line"
    mkdir -p "$raw" "$line"
    # The line's crate alone, with the repository's lock beside it: its libraries are the gateway's own versions.
    cp -R "$here/../crates/duowave-line/Cargo.toml" "$here/../crates/duowave-line/src" "$here/../Cargo.lock" "$line/"
    # The image's name in the machine's store: DuoWave makes its container by it.
    image="duowave-agent-box-$box:$version"
    # Uncompressed layers: zstd packs the whole better than the gzip inside would.
    docker buildx build --platform "linux/$platform" -f "$here/$box/Dockerfile" --build-context "line-crate=$line" \
        --target line --provenance=false \
        --output "type=docker,dest=$raw/image.tar,name=$image,compression=uncompressed,force-compression=true" "$here"
    size="$(wc -c < "$raw/image.tar" | tr -d '[:space:]')"
    zstd -q -12 -T0 --rm "$raw/image.tar" -o "$raw/image.tar.zst"
    describe "$raw" image "$image" image.tar.zst "$size"
    pack "$name-image.tar" "$raw" box.json image.tar.zst
fi

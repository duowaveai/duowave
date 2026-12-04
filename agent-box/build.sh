#!/usr/bin/env bash
# Builds one agent box for this processor (or the one named) and packs it into the file a release carries:
#
#   agent-box/build.sh <hermes|light> [arm64|amd64] [out-dir]
#
# The kernel (agent-box/kernel) is built first and given to the box's Dockerfile as the build context `kernel`; Docker's
# cache keeps it between boxes. Out: duowave-agent-box-<number>-<arch>.tar for the box «hermes» (its old name: the
# releases `agent-box-<n>`), duowave-agent-box-<box>-<number>-<arch>.tar for any other (the releases
# `agent-box-<box>-<n>`), each with box.json, kernel, disk.img.zst, and its .sha256. Needs Docker with BuildKit. The
# desktop app checks the file's sha256 against crates/duowave-pc/src/own_agent/release.rs.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
box="${1:-}"
if [ -z "$box" ] || [ ! -f "$here/$box/Dockerfile" ] || [ ! -f "$here/$box/VERSION" ]; then
    echo "usage: agent-box/build.sh <box> [arm64|amd64] [out-dir]; boxes: $(cd "$here" && ls -d */VERSION | cut -d/ -f1 | tr '\n' ' ')" >&2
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
kernel="$out/kernel-$arch"
raw="$out/raw-$box-$arch"
rm -rf "$kernel" "$raw"
mkdir -p "$kernel" "$raw"

docker buildx build --platform "linux/$platform" --target out --output "type=local,dest=$kernel" "$here/kernel"
docker buildx build --platform "linux/$platform" -f "$here/$box/Dockerfile" --build-context "kernel=$kernel" \
    --target box --output "type=local,dest=$raw" "$here"

arg() { sed -n "s/^ARG $1=//p" "$2" | head -1; }
agent="$(sed -n 's/.*"agent": *"\([^"]*\)".*/\1/p' "$here/$box/box.json")"
sum() { shasum -a 256 "$1" | cut -d' ' -f1; }
python3 - "$raw/box.json" <<EOF
import json, sys
json.dump({
    "box": "$box",
    "version": "$version",
    "arch": "$arch",
    "agent": {"name": "$agent", "source": "$(arg AGENT_SOURCE "$here/$box/Dockerfile")", "version": "$(arg AGENT_VERSION "$here/$box/Dockerfile")"},
    "kernel": {"version": "$(arg KERNEL_VERSION "$here/kernel/Dockerfile")", "file": "kernel", "sha256": "$(sum "$raw/kernel")"},
    "disk": {"file": "disk.img.zst", "sha256": "$(sum "$raw/disk.img.zst")", "size": "$(arg DISK_SIZE "$here/$box/Dockerfile")"},
}, open(sys.argv[1], "w"), indent=2)
EOF

if [ "$box" = hermes ]; then
    name="duowave-agent-box-$version-$arch.tar"
else
    name="duowave-agent-box-$box-$version-$arch.tar"
fi
# Plain entries only: a Mac's tar would add `._…` files and pax headers for the files' extended attributes.
COPYFILE_DISABLE=1 tar --format ustar -C "$raw" -cf "$out/$name" box.json kernel disk.img.zst
( cd "$out" && shasum -a 256 "$name" > "$name.sha256" )
ls -l "$out/$name"
cat "$out/$name.sha256"

#!/usr/bin/env bash
# Builds the agent's machine for this processor (or the one named) and packs it into the file a release carries:
#
#   agent-box/build.sh [arm64|amd64] [out-dir]
#
# Out: duowave-agent-box-<version>-<aarch64|x86_64>.tar (box.json, kernel, disk.img.zst) and its .sha256. Needs Docker
# with BuildKit. The desktop app checks the file's sha256 against crates/duowave-pc/src/own_agent/release.rs.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
version="$(tr -d '[:space:]' < "$here/VERSION")"
platform="${1:-}"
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
out="${2:-$here/dist}"
raw="$out/raw-$arch"
rm -rf "$raw"
mkdir -p "$raw"

docker buildx build --platform "linux/$platform" --target box --output "type=local,dest=$raw" "$here"

hermes_image="$(sed -n 's/^ARG HERMES_IMAGE=//p' "$here/Dockerfile")"
hermes_version="$(sed -n 's/^ARG HERMES_VERSION=//p' "$here/Dockerfile")"
kernel_version="$(sed -n 's/^ARG KERNEL_VERSION=//p' "$here/Dockerfile")"
disk_size="$(sed -n 's/^ARG DISK_SIZE=//p' "$here/Dockerfile")"
sum() { shasum -a 256 "$1" | cut -d' ' -f1; }
python3 - "$raw/box.json" <<EOF
import json, sys
json.dump({
    "version": "$version",
    "arch": "$arch",
    "hermes": {"image": "$hermes_image", "version": "$hermes_version"},
    "kernel": {"version": "$kernel_version", "file": "kernel", "sha256": "$(sum "$raw/kernel")"},
    "disk": {"file": "disk.img.zst", "sha256": "$(sum "$raw/disk.img.zst")", "size": "$disk_size"},
}, open(sys.argv[1], "w"), indent=2)
EOF

name="duowave-agent-box-$version-$arch.tar"
# Plain entries only: a Mac's tar would add `._…` files and pax headers for the files' extended attributes.
COPYFILE_DISABLE=1 tar --format ustar -C "$raw" -cf "$out/$name" box.json kernel disk.img.zst
( cd "$out" && shasum -a 256 "$name" > "$name.sha256" )
ls -l "$out/$name"
cat "$out/$name.sha256"

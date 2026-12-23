#!/usr/bin/env bash
# Screen control on a Linux desktop of its own, in Docker (docs/plans/touch-windows-linux.md). By hand, after a change
# in how Linux's screen is read or in the door, and after a new pin of Dexter. No card and no model are needed.
#
#   scripts/dev/touch-linux/run.sh           what is read under a press: crates/duowave-screen/tests/linux.rs
#   scripts/dev/touch-linux/run.sh dexter    DuoWave's installer brings Dexter's client by its pins, about 90 MB, then the
#                                            door with it: crates/duowave-pc/src/touch/{install,session}.rs.
#
# Wants Docker and cargo-zigbuild. The container goes when the run ends; the image `duowave-touch-linux` stays.
set -euo pipefail
cd "$(dirname "$0")/../../.."
here=$PWD/scripts/dev/touch-linux
case "$(uname -m)" in
  arm64 | aarch64) target=aarch64-unknown-linux-musl ;;
  *) target=x86_64-unknown-linux-musl ;;
esac

# The test program cargo builds for Linux, by its path.
program() {
  CARGO_TARGET_DIR=$PWD/target/touch-linux cargo-zigbuild test --no-run --target "$target" --message-format=json "$@" |
    sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1
}

case "${1:-screen}" in
  screen) tests=$(program -p duowave-screen --test linux) commit= ;;
  dexter)
    tests=$(program -p duowave-pc --features pc --lib)
    commit=$(sed -n 's/^    commit: "\(.*\)",$/\1/p' crates/duowave-pc/src/touch/catalog.rs)
    ;;
  *) echo "run.sh [screen|dexter]" >&2 && exit 1 ;;
esac
docker build --quiet --tag duowave-touch-linux "$here"
docker run --rm --init -e DEXTER="$commit" -v "$tests:/tests:ro" -v "$here:/box:ro" duowave-touch-linux bash /box/desktop.sh

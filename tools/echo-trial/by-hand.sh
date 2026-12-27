#!/bin/sh
# The check by hand: our phrases aloud, a microphone chosen by name, the cancellers after it. Plays sound and records.
#   by-hand.sh <folder of prepare.sh> <folder for the recording, outside git> [<program with --asr-worker> <model.gguf>]
# macOS asks once whether the Terminal may use the microphone. Delete the recording's folder afterwards.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
sound=$1; to=$2; shift 2
case "$to" in "$here"/*) echo "the recording's folder must be outside the repository" >&2; exit 1;; esac
[ $# -eq 2 ] && set -- --asr "$1" --model "$2"
CARGO_INCREMENTAL=0 cargo build --quiet --release --manifest-path "$here/Cargo.toml" --features by-hand --bin by-hand
exec "$here/target/release/by-hand" record --sound "$sound" --to "$to" "$@"

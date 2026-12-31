#!/bin/sh
# The five core crates build alone from the public tree, the way a program takes them (docs/plans/hearing-core-and-
# apps.md, «The shape»): as dependencies of a crate outside this workspace, with the features a program turns on, and
# with no DuoWave floor inside (check-core-deps.sh). publish.sh runs it on the tree before committing it: a core that
# leans on a file the public tree leaves out, or on something only this workspace has, stops the publish.
#
#   scripts/release/check-cores.sh <public tree>
#
# The dependencies come from the build cache of the main checkout (its target/, or CARGO_TARGET_DIR): the program
# made here has the workspace's versions (its Cargo.lock) and build profiles, so only the five crates are checked anew.
set -eu
TREE=$(cd "${1:?usage: scripts/release/check-cores.sh <public tree>}" && pwd)
COMMON=$(git -C "$(dirname "$0")" rev-parse --path-format=absolute --git-common-dir)
TARGET=${CARGO_TARGET_DIR:-$(dirname "$COMMON")/target}

sh "$TREE/scripts/check-core-deps.sh" "$TREE"

PROGRAM=$(mktemp -d)/program
trap 'rm -rf "$(dirname "$PROGRAM")"' EXIT
mkdir -p "$PROGRAM/src"
cat > "$PROGRAM/Cargo.toml" <<EOF
# A program of the check's own: the cores by path, with the features the dictation and call-notes programs use.
[package]
name = "core-check"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
duowave-hearing = { path = "$TREE/crates/duowave-hearing", features = ["local", "silero"] }
duowave-speech = { path = "$TREE/crates/duowave-speech" }
duowave-capture = { path = "$TREE/crates/duowave-capture" }
duowave-dictation = { path = "$TREE/crates/duowave-dictation", features = ["keys", "insert"] }
duowave-meetings = { path = "$TREE/crates/duowave-meetings" }

[workspace]

EOF
sed -n '/^\[profile\./,$p' "$TREE/Cargo.toml" >> "$PROGRAM/Cargo.toml"
echo 'pub use {duowave_capture, duowave_dictation, duowave_hearing, duowave_meetings, duowave_speech};' > "$PROGRAM/src/lib.rs"
cp "$TREE/Cargo.lock" "$PROGRAM/Cargo.lock"

echo "checking the cores as a program takes them (the first run builds their dependencies: minutes)"
CARGO_TARGET_DIR=$TARGET CARGO_INCREMENTAL=0 cargo check --quiet --manifest-path "$PROGRAM/Cargo.toml"
echo "the cores build alone from the public tree"

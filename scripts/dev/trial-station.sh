#!/usr/bin/env bash
# The speaker's program for a trial app (scripts/dev/trial-build.sh): built from this checkout, signed with a key made for
# it alone, and put beside the app. A trial app has no program for a speaker inside and would take the released one of its
# version, so a hub moved onto a speaker would not be what is tried.
#
#   scripts/dev/trial-station.sh <name>
#
# Leaves in test-builds/<name>/: duowave-station-aarch64.tar.gz, its .sig and station.pub. Open the app with
#   --env STATION_PAYLOAD_FILE=<the archive> --env UPDATE_PUBKEY="$(cat station.pub)"
# and «Move the hub to a speaker» takes it (crates/duowave-home/src/placement/payload.rs). The secret half of the key is
# deleted. Needs cargo-zigbuild with zig, the target aarch64-unknown-linux-musl, the Tauri CLI and a built panel
# (panel/dist): the program carries it.
set -euo pipefail

die() { echo "trial-station: $*" >&2; exit 1; }

[ $# -eq 1 ] || die "usage: scripts/dev/trial-station.sh <name>"
root=$(cd "$(dirname "$0")/../.." && pwd)
dest="${TEST_BUILDS:-$(dirname "$root")/test-builds}/$1"
[ -d "$dest" ] || die "$dest is not there: build the app first (scripts/dev/trial-build.sh)"
[ -f "$root/panel/dist/index.html" ] || die "panel/dist is not built"
target=${CARGO_TARGET_DIR:-$root/target}
archive="$dest/duowave-station-aarch64.tar.gz"
[ ! -e "$archive" ] || die "$archive exists"

# cargo does not see a panel that was built after the last build.
touch "$root/panel/dist"
(cd "$root" &&
  DUOWAVE_PACKAGES_FEED=${DUOWAVE_PACKAGES_FEED:-https://packages.duowave.app/catalog.json} \
    cargo zigbuild -p duowave --profile station --target aarch64-unknown-linux-musl --no-default-features --features station)
program="$target/aarch64-unknown-linux-musl/station/duowave"
[ -f "$program" ] || die "the build left no $program"

# Packed as the release packs it (.github/workflows/release.yml, «Archive»): the program and what it says of itself.
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$root/desktop/src-tauri/tauri.conf.json")
keys=$(mktemp -d)
packed=$(mktemp -d)
trap 'rm -rf "$keys" "$packed"' EXIT
cp "$program" "$packed/duowave"
printf '{"version":"%s","platform":"duowave-station-aarch64"}\n' "$version" > "$packed/release.json"
COPYFILE_DISABLE=1 tar -czf "$archive" -C "$packed" duowave release.json
(cd "$root/desktop/src-tauri" &&
  cargo tauri signer generate --ci -p "" -w "$keys/trial.key" -f >/dev/null &&
  cargo tauri signer sign -f "$keys/trial.key" -p "" "$archive" >/dev/null)
cp "$keys/trial.key.pub" "$dest/station.pub"
echo "trial-station: $archive ($(($(stat -f %z "$program" 2>/dev/null || stat -c %s "$program") / 1024 / 1024)) MiB unpacked)"

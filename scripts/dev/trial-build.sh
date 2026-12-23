#!/usr/bin/env bash
# A trial build of the Mac app for the owner's hand checks (docs/plans/touch-ux.md, item 5), signed with this Mac's
# Developer ID instead of ad hoc. macOS keeps a permission (the microphone, Accessibility, screen and sound recording)
# for an app by its signature's identity: an ad-hoc build is a new app each time, so every trial build asked for all of
# them again, and the installed app after it once more. Signed with the same Developer ID and identifier as the
# installed DuoWave, a trial build keeps them both ways. It is not notarized: it runs on this Mac only.
#
#   scripts/dev/trial-build.sh <name> [<note>]
#
# Builds the app (`cargo tauri build --bundles app` in desktop/src-tauri, the packages' feed of the releases), signs it
# with scripts/release/mac-sign.sh --no-notarize, and copies it to test-builds/<name>/DuoWave.app beside the checkout with
# BUILD.txt: the commit, whether the tree had changes, the version, the signature, the binary's sha256, and <note>.
# A folder that exists is never written over. TEST_BUILDS sets another place; APPLE_SIGNING_IDENTITY another identity
# (mac-sign.sh's own variable).
set -euo pipefail

die() { echo "trial-build: $*" >&2; exit 1; }

[ "$(uname -s)" = Darwin ] || die "a Mac app: run on a Mac"
[ $# -ge 1 ] && [ $# -le 2 ] || die "usage: scripts/dev/trial-build.sh <name> [<note>]"
name=$1
note=${2:-}
case "$name" in
  ""|*/*|.*) die "a plain folder name, not «${name}»" ;;
esac

root=$(cd "$(dirname "$0")/../.." && pwd)
builds=${TEST_BUILDS:-$(dirname "$root")/test-builds}
dest="$builds/$name"
[ ! -e "$dest" ] || die "$dest exists: pick another name"
identities=$(security find-identity -v -p codesigning)
grep -qF "${APPLE_SIGNING_IDENTITY:-Developer ID Application}" <<<"$identities" \
  || die "no «${APPLE_SIGNING_IDENTITY:-Developer ID Application}» identity in this Mac's keychains"

commit=$(git -C "$root" rev-parse --short=8 HEAD)
dirty=$(git -C "$root" status --porcelain | wc -l | tr -d ' ')
version=$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$root/desktop/src-tauri/tauri.conf.json")
target=${CARGO_TARGET_DIR:-$root/target}
app="$target/release/bundle/macos/DuoWave.app"

(cd "$root/desktop/src-tauri" &&
  DUOWAVE_PACKAGES_FEED=${DUOWAVE_PACKAGES_FEED:-https://packages.duowave.app/catalog.json} \
    cargo tauri build --bundles app)
[ -d "$app" ] || die "the build left no $app"
"$root/scripts/release/mac-sign.sh" --no-notarize "$app"

mkdir -p "$builds"
ditto "$app" "$dest/DuoWave.app"
binary=$(shasum -a 256 "$dest/DuoWave.app/Contents/MacOS/duowave-desktop" | cut -d' ' -f1)
team=$(codesign -dv "$dest/DuoWave.app" 2>&1 | sed -n 's/^TeamIdentifier=//p')
[ -n "$team" ] && [ "$team" != "not set" ] || die "$dest/DuoWave.app has no team in its signature"
{
  echo "DuoWave trial app «${name}».${note:+ $note}"
  echo
  echo "Build:"
  echo "- Built $(date +%Y-%m-%d) at commit $commit$([ "$dirty" = 0 ] && echo ", no uncommitted changes" \
    || echo ", with $dirty uncommitted changes")."
  echo "- Version $version. Command: scripts/dev/trial-build.sh (cargo tauri build --bundles app)."
  echo "- Signed with the Developer ID, not notarized: the installed app's permissions hold for it, and back."
  echo "- duowave-desktop sha256 $binary"
} > "$dest/BUILD.txt"
echo "trial-build: $dest/DuoWave.app"

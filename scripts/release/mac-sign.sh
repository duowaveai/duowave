#!/usr/bin/env bash
# DuoWave for macOS signed with a Developer ID and notarized by Apple, so that macOS knows every new version as the
# same app. Its permissions (the microphone, Accessibility for dictation, screen and sound recording) and the
# Keychain's «Always allow» for the gateway's key then stay across updates, and a downloaded app opens without
# Gatekeeper's warning. `tauri build` signs ad-hoc (bundle.macOS.signingIdentity "-"): that signature names only the
# build's own hash, so to macOS each version was a new app that had to ask for everything again.
#
#   scripts/release/mac-sign.sh [--no-notarize] [--identity <name|hash|->] [--entitlements <plist>] <app> [<dmg>]
#
# <app> is a bundle, signed in place, or the updater's archive (DuoWave.app at its top, release.yml «The app's update
# file»): unpacked, signed and packed again under its own name. <dmg> is the disk image Tauri made in the same build.
# Its app is replaced by the signed one, its layout is kept, and the image itself is signed. With an image only the
# image goes to Apple: Apple's notary gives a ticket to the image and to the app inside it, so the app's ticket is
# stapled from that one notarization (one wait per Mac, not two). The app inside the image carries no ticket of its
# own; Gatekeeper asks Apple about it on its first start. Without an image the app goes to Apple by itself.
#
# The certificate: APPLE_CERTIFICATE (a .p12 in base64) with APPLE_CERTIFICATE_PASSWORD, imported into a keychain of
# its own that goes at the end (CI). Otherwise --identity or APPLE_SIGNING_IDENTITY from this Mac's keychains,
# "Developer ID Application" by default: a Mac where the owner's certificate is installed. "-" signs ad-hoc, only to
# check this script, and needs --no-notarize.
#
# Notarization: an App Store Connect API key, APPLE_API_KEY (its id) and APPLE_API_ISSUER, with the .p8 itself in
# APPLE_API_PRIVATE_KEY (its contents) or APPLE_API_KEY_PATH (a file). Or NOTARY_PROFILE, a profile saved with
# `xcrun notarytool store-credentials`. With --no-notarize it only signs. That is enough for a trial build on this Mac
# to keep its permissions, but not for an app downloaded on another Mac.
set -euo pipefail

die() { echo "mac-sign: $*" >&2; exit 1; }

root=$(cd "$(dirname "$0")/../.." && pwd)
entitlements="$root/desktop/src-tauri/entitlements.plist"
identity=${APPLE_SIGNING_IDENTITY:-Developer ID Application}
notarize=1
target=""
dmg=""

while [ $# -gt 0 ]; do
  case "$1" in
    --no-notarize) notarize=0 ;;
    --identity) [ $# -ge 2 ] || die "--identity needs a value"; identity=$2; shift ;;
    --entitlements) [ $# -ge 2 ] || die "--entitlements needs a file"; entitlements=$2; shift ;;
    -h|--help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
    -*) die "unknown option $1" ;;
    *)
      if [ -z "$target" ]; then target=$1
      elif [ -z "$dmg" ]; then dmg=$1
      else die "one app and one disk image at most"
      fi ;;
  esac
  shift
done

[ "$(uname -s)" = Darwin ] || die "codesign, notarytool and hdiutil are macOS' own: run on a Mac"
[ -n "$target" ] || die "which app? See --help"
[ -e "$target" ] || die "$target: no such file"
[ -z "$dmg" ] || [ -f "$dmg" ] || die "$dmg: no such disk image"
[ -f "$entitlements" ] || die "$entitlements: no entitlements file"
if [ -n "${APPLE_CERTIFICATE:-}" ]; then
  [ -n "${APPLE_CERTIFICATE_PASSWORD:-}" ] || die "APPLE_CERTIFICATE without APPLE_CERTIFICATE_PASSWORD"
elif [ "$identity" = "-" ] && [ "$notarize" = 1 ]; then
  die "Apple notarizes nothing signed ad-hoc: --identity - goes with --no-notarize"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/mac-sign.XXXXXX")
keychain=""
keychains_before=""
mounted=""
cleanup() {
  if [ -n "$mounted" ]; then hdiutil detach "$mounted" -force -quiet || true; fi
  if [ -n "$keychain" ]; then
    if [ -n "$keychains_before" ]; then
      (IFS=$'\n'; security list-keychains -d user -s $keychains_before) || true
    fi
    security delete-keychain "$keychain" || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT

# Notarization's key: checked before anything long starts.
api_key_path=""
if [ "$notarize" = 1 ] && [ -z "${NOTARY_PROFILE:-}" ]; then
  if [ -z "${APPLE_API_KEY:-}" ] || [ -z "${APPLE_API_ISSUER:-}" ]; then
    die "notarization needs APPLE_API_KEY and APPLE_API_ISSUER (or NOTARY_PROFILE); --no-notarize only signs"
  fi
  if [ -n "${APPLE_API_PRIVATE_KEY:-}" ]; then
    api_key_path="$work/AuthKey_$APPLE_API_KEY.p8"
    (umask 077 && printf '%s\n' "$APPLE_API_PRIVATE_KEY" > "$api_key_path")
  else
    api_key_path=${APPLE_API_KEY_PATH:-}
    [ -f "$api_key_path" ] || die "the .p8: APPLE_API_PRIVATE_KEY (its contents) or APPLE_API_KEY_PATH (a file)"
  fi
fi
notarytool() {
  if [ -n "${NOTARY_PROFILE:-}" ]; then
    xcrun notarytool "$@" --keychain-profile "$NOTARY_PROFILE"
  else
    xcrun notarytool "$@" --key "$api_key_path" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER"
  fi
}

# The certificate: from APPLE_CERTIFICATE into a keychain of this run only, or found in this Mac's keychains. Either
# way codesign gets its SHA-1, so two certificates under one name (an old one and its renewal) cannot confuse it.
if [ -n "${APPLE_CERTIFICATE:-}" ]; then
  keychain="$work/signing.keychain-db"
  keychain_password=$(openssl rand -hex 24)
  security create-keychain -p "$keychain_password" "$keychain"
  security set-keychain-settings -lut 21600 "$keychain"
  security unlock-keychain -p "$keychain_password" "$keychain"
  (umask 077 && printf '%s' "$APPLE_CERTIFICATE" | base64 --decode > "$work/certificate.p12") \
    || die "APPLE_CERTIFICATE is not base64"
  security import "$work/certificate.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign >/dev/null \
    || die "the .p12 did not import: a wrong APPLE_CERTIFICATE_PASSWORD?"
  rm -f "$work/certificate.p12"
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$keychain_password" "$keychain" >/dev/null
  # codesign builds the certificate's chain from the search list, so the keychain joins it until the end.
  keychains_before=$(security list-keychains -d user | sed -e 's/^[[:space:]]*"//' -e 's/"[[:space:]]*$//')
  (IFS=$'\n'; security list-keychains -d user -s "$keychain" $keychains_before)
  identity=$(security find-identity -v -p codesigning "$keychain" | awk '/"Developer ID Application: / { print $2; exit }')
  [ -n "$identity" ] || die "no valid «Developer ID Application» certificate in APPLE_CERTIFICATE"
elif [ "$identity" != "-" ]; then
  found=$(security find-identity -v -p codesigning | grep -F "$identity" || true)
  case "$(printf '%s\n' "$found" | grep -c .)" in
    0) die "no valid signing certificate «$identity» in this Mac's keychains" ;;
    1) identity=$(printf '%s\n' "$found" | awk '{ print $2 }') ;;
    *) printf '%s\n' "$found" >&2; die "several certificates match «$identity»: give one's hash with --identity" ;;
  esac
fi
if [ "$identity" = "-" ]; then timestamp="--timestamp=none"; else timestamp="--timestamp"; fi
sign() { codesign --force --sign "$identity" "$timestamp" "$@"; }

# A field of a JSON answer, empty when there is none. plutil prints its own errors to stdout, so only its success
# counts (0.35.2 took one of those errors for a submission's id).
json_field() {
  local value
  if value=$(plutil -extract "$2" raw -o - "$1" 2>/dev/null); then printf '%s' "$value"; fi
}

# Notarized means Accepted, and Apple's log says why when it is not. The upload and the wait are apart: the notary
# service's answers time out now and then (0.35.2 lost a wait to «The request timed out» after half an hour while the
# submission itself went on), so a wait that breaks waits again on the same submission, up to NOTARY_WAIT_MINUTES.
notarize() {
  local file=$1 name answer id status try deadline
  name=$(basename "$file")
  answer="$work/notary-$name.json"
  echo "Notarizing $name (minutes, sometimes more)"
  id=""
  for try in 1 2 3; do
    if notarytool submit "$file" --output-format json > "$answer"; then id=$(json_field "$answer" id); fi
    [ -z "$id" ] || break
    echo "mac-sign: the upload of $name failed (try $try of 3)" >&2
    [ "$try" = 3 ] || sleep 30
  done
  [ -n "$id" ] || die "Apple did not take $name"
  echo "submitted: $id"
  deadline=$(( $(date +%s) + ${NOTARY_WAIT_MINUTES:-100} * 60 ))
  while :; do
    notarytool wait "$id" --timeout 20m || echo "mac-sign: the wait for $id broke off: asking again" >&2
    status=""
    if notarytool info "$id" --output-format json > "$answer"; then status=$(json_field "$answer" status); fi
    case "$status" in Accepted|Invalid|Rejected) break ;; esac
    [ "$(date +%s)" -lt "$deadline" ] || die "no answer about $name in ${NOTARY_WAIT_MINUTES:-100} minutes (submission $id)"
    sleep 20
  done
  if [ "$status" != "Accepted" ]; then
    if notarytool log "$id" "$work/notary-log.json"; then cat "$work/notary-log.json" >&2; fi
    die "notarization of $name: $status (submission $id)"
  fi
  echo "Accepted: $id"
}

# Gatekeeper's own verdict on a notarized file. A Mac with assessments turned off answers «override=security
# disabled» to anything: that is said, not taken for a pass or a failure.
gatekeeper() {
  local verdict
  verdict=$(spctl --assess --verbose=2 "$@" 2>&1 || true)
  echo "$verdict"
  case "$verdict" in
    *"source=Notarized Developer ID"*) ;;
    *"override=security disabled"*) echo "mac-sign: Gatekeeper's assessments are off on this Mac: not checked" >&2 ;;
    *) die "Gatekeeper does not accept it" ;;
  esac
}

# Inside out: every program in the bundle under the hardened runtime, then the bundle with its entitlements (that
# signs its main program). A nested bundle (a framework, a helper app) would need its own signature as a bundle:
# DuoWave has none, so one that appears stops the script instead of going out half signed.
sign_app() {
  local app=$1 main nested file
  main="$app/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")"
  [ -f "$main" ] || die "$app: no main program"
  nested=$(find "$app/Contents" -mindepth 1 -type d \( -name '*.app' -o -name '*.framework' -o -name '*.appex' \
    -o -name '*.xpc' -o -name '*.bundle' -o -name '*.plugin' \) -print)
  [ -z "$nested" ] || die "nested bundles this script does not sign: $nested"
  find "$app/Contents" -type f -print | while IFS= read -r file; do
    [ "$file" != "$main" ] || continue
    case "$(file -b "$file")" in
      Mach-O*) echo "signing ${file#"$app"/}"; sign --options runtime "$file" ;;
    esac
  done
  echo "signing $(basename "$app")"
  sign --options runtime --entitlements "$entitlements" "$app"
}

# The signature holds, carries the hardened runtime and every entitlement of the file, and (unless ad-hoc) is a
# Developer ID whose requirement names the team, not this build's hash: the part that keeps the permissions.
check_app() {
  local app=$1 details requirement held key
  codesign --verify --strict --deep --verbose=2 "$app"
  details=$(codesign -dv --verbose=2 "$app" 2>&1)
  printf '%s\n' "$details" | grep -E '^(Identifier|Authority|TeamIdentifier|CodeDirectory)' || true
  printf '%s\n' "$details" | grep -q 'flags=.*runtime' || die "$app: no hardened runtime"
  held=$(codesign -d --entitlements - "$app" 2>/dev/null || true)
  for key in $(plutil -convert json -o - "$entitlements" | tr ',{}' '\n\n\n' | sed -n 's/^[[:space:]]*"\([^"]*\)"[[:space:]]*:.*/\1/p'); do
    printf '%s\n' "$held" | grep -qF "$key" || die "$app: entitlement $key is missing"
  done
  requirement=$(codesign -d -r- "$app" 2>&1 | sed -n 's/^#* *designated => //p')
  echo "designated requirement: $requirement"
  if [ "$identity" != "-" ]; then
    printf '%s\n' "$details" | grep -q '^Authority=Developer ID Application: ' || die "$app: not a Developer ID signature"
    printf '%s\n' "$details" | grep -q '^TeamIdentifier=[A-Z0-9]\{10\}$' || die "$app: no team in the signature"
    case "$requirement" in *cdhash*|"") die "$app: the requirement names a build's hash, not the team" ;; esac
  fi
}

# The app: in place, or out of the updater's archive.
case "$target" in
  *.app|*.app/)
    app=${target%/}
    archive="" ;;
  *.tar.gz)
    archive=$target
    mkdir "$work/unpacked"
    tar -xzf "$archive" -C "$work/unpacked"
    app=$(find "$work/unpacked" -mindepth 1 -maxdepth 1 -name '*.app' -type d)
    [ "$(printf '%s\n' "$app" | grep -c .)" = 1 ] || die "$archive: expected one .app at its top" ;;
  *) die "$target: a .app or the updater's .app.tar.gz" ;;
esac
[ -f "$app/Contents/Info.plist" ] || die "$app: not an app bundle"

sign_app "$app"
check_app "$app"

# The disk image: opened writable with room to spare, its app swapped for the signed one (the window's layout, the
# background and the Applications link stay), closed in its own format, then signed and notarized as a whole.
if [ -n "$dmg" ]; then
  format=$(hdiutil imageinfo "$dmg" | sed -n 's/^Format: //p' | head -n 1)
  [ -n "$format" ] || die "$dmg: hdiutil does not read its format"
  hdiutil convert "$dmg" -format UDRW -o "$work/writable.dmg" -quiet
  sectors=$(hdiutil resize -limits "$work/writable.dmg" | awk 'NF >= 3 { print $2; exit }')
  [ -n "$sectors" ] || die "$dmg: hdiutil does not tell its size"
  hdiutil resize -sectors $((sectors + 204800)) "$work/writable.dmg"
  mkdir "$work/volume"
  hdiutil attach "$work/writable.dmg" -readwrite -nobrowse -noverify -noautoopen -mountpoint "$work/volume" -quiet
  mounted="$work/volume"
  old=$(find "$work/volume" -mindepth 1 -maxdepth 1 -name '*.app' -type d)
  [ "$(printf '%s\n' "$old" | grep -c .)" = 1 ] || die "$dmg: expected one .app in the image"
  rm -rf "$old"
  ditto "$app" "$old"
  codesign --verify --strict --deep "$old"
  sync
  hdiutil detach "$work/volume" -quiet || { sleep 3; hdiutil detach "$work/volume" -force -quiet; }
  mounted=""
  out="$work/$(basename "$dmg")"
  case "$format" in
    UDZO) hdiutil convert "$work/writable.dmg" -format UDZO -imagekey zlib-level=9 -o "$out" -quiet ;;
    *) hdiutil convert "$work/writable.dmg" -format "$format" -o "$out" -quiet ;;
  esac
  sign "$out"
  codesign --verify --verbose=2 "$out"
  if [ "$notarize" = 1 ]; then
    notarize "$out"
    xcrun stapler staple "$out"
    xcrun stapler validate "$out"
    gatekeeper --type open --context context:primary-signature "$out"
  fi
  mv -f "$out" "$dmg"
  echo "image done: $dmg ($format)"
elif [ "$notarize" = 1 ]; then
  ditto -c -k --keepParent "$app" "$work/app.zip"
  notarize "$work/app.zip"
  rm -f "$work/app.zip"
fi

# The app's ticket, stapled to the bundle so the updater's copy opens without asking Apple. Right after an image's
# notarization the ticket of the app inside may take a moment to be found: a few tries.
if [ "$notarize" = 1 ]; then
  for try in 1 2 3 4 5 6; do
    if xcrun stapler staple "$app"; then break; fi
    [ "$try" != 6 ] || die "Apple has no ticket for $(basename "$app")"
    echo "mac-sign: no ticket for the app yet (try $try of 6)" >&2
    sleep 20
  done
  xcrun stapler validate "$app"
  gatekeeper --type execute "$app"
fi

if [ -n "$archive" ]; then
  COPYFILE_DISABLE=1 tar -czf "$work/repacked.tar.gz" -C "$(dirname "$app")" "$(basename "$app")"
  # What the updater will unpack: the signature (and the ticket) hold there too.
  mkdir "$work/repacked"
  tar -xzf "$work/repacked.tar.gz" -C "$work/repacked"
  codesign --verify --strict --deep "$work/repacked/$(basename "$app")"
  if [ "$notarize" = 1 ]; then xcrun stapler validate -q "$work/repacked/$(basename "$app")"; fi
  rm -rf "$work/repacked"
  mv -f "$work/repacked.tar.gz" "$archive"
  echo "packed again: $archive"
fi

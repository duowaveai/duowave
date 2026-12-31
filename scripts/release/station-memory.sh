#!/bin/sh
# What the station's build takes, against scripts/release/station-limits.json: the program's size, the memory of a
# gateway with nothing in it half a minute after its start, and the memory of the process that puts an update in
# (docs/plans/station-update-low-memory.md). A station has 238 MB of memory and no swap: a version that grew by 48 MB
# unseen could not be replaced any more (public issue 20).
#
# The update itself is tried on the way with the very program: `duowave serve --take-update` with a build that is not
# the version it names (the gateway on the disk must run again and say why), then with a good one (it must run).
#
#   scripts/release/station-memory.sh <duowave>
#
# The station is a folder made for it and removed after (DUOWAVE_STATION_ROOT). Memory is read from /proc, so only
# Linux measures it: elsewhere the station variant built for that machine is tried without the numbers.
#
# STATION_MEMORY_SETTLE_SECS: how long the gateway settles before it is measured (30).
set -eu
PROGRAM=${1:?the station build: duowave}
LIMITS=$(dirname "$0")/station-limits.json
PORT=${STATION_MEMORY_PORT:-18790}
ROOT=$(mktemp -d)
ROOT=$(cd "$ROOT" && pwd -P)
DIR=$ROOT/data/opt/duowave
BIN=$DIR/bin/duowave
UPDATES=$ROOT/tmp/duowave-updates
LOG=$ROOT/log
failures=0
pid=

# shellcheck disable=SC2329 # called by the trap
clean() {
    [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
    rm -rf "$ROOT"
}
trap clean EXIT
trap 'exit 1' INT TERM

fail() {
    echo "FAIL $1"
    failures=$((failures + 1))
}
limit() { sed -n "s/.*\"$1\": *\([0-9]*\).*/\1/p" "$LIMITS"; }
# within <what> <measured KB> <the limit's name>
within() {
    if [ -z "$2" ]; then
        [ ! -d /proc/self ] || fail "$1: not measured"
        [ -d /proc/self ] || echo "-- $1: measured on Linux only"
        return 0
    fi
    most=$(limit "$3")
    echo "$1: $((($2 + 512) / 1024)) MB, at most $most MB"
    [ "$2" -le $((most * 1024)) ] || fail "$1 is over $3 of $(basename "$LIMITS")"
}
anon_kb() { sed -n 's/^RssAnon:[^0-9]*\([0-9]*\).*/\1/p' "$1" 2>/dev/null || true; }

within "the program" $(($(wc -c <"$PROGRAM") / 1024)) programMb

mkdir -p "$DIR/bin" "$DIR/gateway" "$ROOT/proc" "$ROOT/system/vendor/quasar"
cp "$PROGRAM" "$BIN"
chmod 755 "$BIN"
echo /data/opt/duowave/bin/duowave >"$DIR/gateway-bin"
echo pc >"$DIR/managed-by"
# A Lite 2 once its gateway has ended: room for the trial from memory, and for nothing much more.
printf 'MemTotal: 243712 kB\nMemAvailable: 145000 kB\n' >"$ROOT/proc/meminfo"
printf '%s\n' '{"aliced":{"uniProxyUrl":"ws://127.0.0.1:8790/uni.ws","uniProxyQuicUrl":""},"common":{"deviceType":"yandexmidi"}}' \
    >"$ROOT/system/vendor/quasar/quasar.cfg"

# An update whose program answers `version` with $1: its archive and the order for it. While it answers, the process that
# asks holds all it holds.
order() {
    mkdir -p "$UPDATES" "$ROOT/build"
    cat >"$ROOT/build/duowave" <<EOF
#!/bin/sh
case \$1 in
    version)
        cat "/proc/\$PPID/status" >"$ROOT/asked-by" 2>/dev/null
        echo "duowave $1"
        ;;
    serve)
        [ \$# = 1 ] && echo "\$\$" >"$ROOT/new-version-runs"
        exec sleep 60
        ;;
esac
# $(head -c 3000 /dev/zero | tr '\0' x)
EOF
    chmod 755 "$ROOT/build/duowave"
    printf '{"version":"99.0.0","platform":"duowave-station-aarch64"}\n' >"$ROOT/build/release.json"
    tar -czf "$UPDATES/archive-1" -C "$ROOT/build" duowave release.json
    printf '{"version":"99.0.0","archive":"%s","reserveKb":40960,"appsKb":0}' "$UPDATES/archive-1" >"$UPDATES/order.json"
}
take() {
    DUOWAVE_STATION_ROOT=$ROOT DUOWAVE_ROLE=station DATA_DIR=$DIR/gateway PORT=$PORT CALLS_STATION_MIC_PORT='' \
        "$BIN" serve --take-update "$UPDATES/order.json" >>"$LOG" 2>&1 &
    pid=$!
}
healthy() { curl -fsS -m 5 -o "$ROOT/health" "http://127.0.0.1:$PORT/health" 2>/dev/null; }

order 98.0.0
take
waited=0
until healthy; do
    waited=$((waited + 1))
    if [ "$waited" -gt 60 ] || ! kill -0 "$pid" 2>/dev/null; then
        cat "$LOG"
        echo "FAIL the gateway on the disk does not run after an update it did not take"
        exit 1
    fi
    sleep 1
done
if grep -q '"notTaken":{[^}]*"reason":"program"' "$ROOT/health" && [ ! -e "$DIR/trying" ] && [ ! -e "$UPDATES/archive-1" ]
then
    echo "ok an update that is not what it names: the gateway on the disk runs again and says why"
else
    cat "$LOG" "$ROOT/health"
    fail "an update that is not what it names"
fi
sleep "${STATION_MEMORY_SETTLE_SECS:-30}"
within "an empty gateway" "$(anon_kb "/proc/$pid/status")" gatewayMb
# Off for the process whatever the kernel gives to everybody (gateway/src/main.rs, `no_huge_pages`). Linux 5.0 and newer
# say it here.
case $(sed -n 's/^THP_enabled:[^0-9]*//p' "/proc/$pid/status") in
    0) echo "ok the gateway takes no transparent huge pages" ;;
    '') echo "this kernel does not say whether the gateway takes huge pages" ;;
    *) fail "the gateway takes transparent huge pages: its memory is counted in pieces of 2 MB" ;;
esac
kill "$pid"
wait "$pid" || true

rm -f "$ROOT/asked-by"
: >"$LOG"
order 99.0.0
take
waited=0
until [ -e "$ROOT/new-version-runs" ] || [ "$waited" -ge 20 ]; do
    waited=$((waited + 1))
    sleep 1
done
if [ "$(cat "$ROOT/new-version-runs" 2>/dev/null)" = "$pid" ] && grep -q '"version":"99.0.0"' "$DIR/trying" &&
    [ ! -e "$UPDATES/order.json" ] && [ ! -e "$UPDATES/archive-1" ]; then
    echo "ok a good update: the new version runs from memory, on trial, as the same process"
else
    cat "$LOG"
    fail "a good update"
fi
within "the process that puts an update in" "$(anon_kb "$ROOT/asked-by")" updateMb

echo "$failures failed"
exit "$failures"

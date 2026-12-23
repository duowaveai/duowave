#!/bin/sh
# The update with the gateway stopped (station-client/update-stopped.sh) in a sandbox, under busybox: a pretend station
# in a folder — its program, its service, its meminfo and disk — and this script in the place of the computer that
# sends the new program. On Linux the last case runs the real gateway.sh with its safety net on the real /proc. Nothing
# touches the machine it runs on beyond a temporary folder.
#
#   sh station-client/tests/update-stopped-check.sh <repository root>
#
# Prints «ok <what>» or «FAIL <what>: <why>» a line each; the exit code is the number of failures.
# The cases are called by their names, and `ok` never fails, so `a && ok || fail` is an if-then-else here.
# shellcheck disable=SC2329,SC2015
set -u
ROOT=$(cd "${1:?the repository root}" && pwd)
SCRIPT=$ROOT/station-client/update-stopped.sh
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
ok() { echo "ok $1"; }
fail() { echo "FAIL $1: $2"; }

mkdir -p "$WORK/stub"
cat >"$WORK/stub/df" <<'EOS'
#!/bin/sh
echo "Filesystem 1K-blocks Used Available Use% Mounted on"
echo "/dev/fake 90000 1000 $(cat "$FAKE_DISK") 1% /data"
EOS
cat >"$WORK/stub/uname" <<'EOS'
#!/bin/sh
echo aarch64
EOS
chmod 755 "$WORK/stub/"*

# A program that names its version; `serve` notes that it runs. `how`: runs, falls (its start leaves nothing running),
# hangs (it runs and does not answer), silent (it does not name its version).
program() {
    cat >"$1" <<EOS
#!/bin/sh
# $3
case "\$1" in
    version) [ "$3" = silent ] || echo "duowave $2" ;;
    serve)
        [ "$3" = falls ] && exit 1
        [ "$3" = hangs ] || echo "$2" >"$C/running"
        sleep 30
        ;;
esac
EOS
    # Its size in KB is what the update counts.
    dd if=/dev/zero bs=1024 count=4 2>/dev/null | tr '\0' '#' >>"$1"
    chmod 755 "$1"
}

# A station for a case, 0.38.0 on it and running; C is its folder.
fresh() {
    C=$WORK/case-$1
    DIR=$C/duowave
    BIN=$DIR/bin/duowave
    BACK=$C/back
    mkdir -p "$DIR/bin" "$DIR/gateway" "$BACK" "$C/proc"
    echo "$BIN" >"$DIR/gateway-bin"
    echo pc >"$DIR/managed-by"
    echo "MemAvailable:     120000 kB" >"$C/proc/meminfo"
    echo 60000 >"$C/disk"
    program "$BIN" 0.38.0 runs
    cp "$BIN" "$C/old"
    program "$C/new" 0.40.2 "${2:-runs}"
    SUM=$(sha256sum "$C/new" | cut -d' ' -f1)
    echo 0.38.0 >"$C/running"
    # The service: what runs is what the program in its place would answer; three quick falls are the safety net's.
    cat >"$DIR/gateway.sh" <<EOS
#!/bin/sh
echo "\$1" >>"$C/service"
case \$1 in
    stop) rm -f "$C/running" ;;
    start)
        how=\$(sed -n '2s/^# //p' "$BIN")
        if [ "\$how" = falls ] && [ -f "$DIR/updated" ] && [ -x "$BIN.previous" ]; then
            mv -f "$BIN" "$BIN.failed" && mv -f "$BIN.previous" "$BIN"
            rm -f "$DIR/updated"
            how=runs
        fi
        [ "\$how" = runs ] && "$BIN" version | cut -d' ' -f2 >"$C/running"
        ;;
esac
exit 0
EOS
}
update() {
    env PATH="$C/stub:$WORK/stub:$PATH" DUOWAVE_DIR="$DIR" DUOWAVE_BACK="$BACK" DUOWAVE_PROC="${PROC:-$C/proc}" \
        FAKE_DISK="$C/disk" DUOWAVE_UPLOAD_WAIT_SECS=2 DUOWAVE_ANSWER_SECS=3 DUOWAVE_HEALTH_WAIT_SECS="${HEALTH:-2}" \
        DUOWAVE_TRIAL_SECS="${TRIAL:-2}" DUOWAVE_SILENT_SECS=2 DUOWAVE_LOOK_SECS=1 \
        DUOWAVE_HEALTH_CMD="[ -f '$C/running' ] && echo \"{\\\"build\\\":{\\\"version\\\":\\\"\$(cat '$C/running')\\\"}}\"" \
        sh "$BACK/update.sh" "$@"
}
state() { cat "$BACK/state" 2>/dev/null; }
# Until the state is one of these words, 20 s at most.
until_state() {
    tries=0
    while [ "$tries" -lt 20 ]; do
        for word; do case "$(state)" in "$word"*) return 0 ;; esac done
        sleep 1
        tries=$((tries + 1))
    done
    return 1
}
# The whole update: begun, the new program sent once the station is ready (`$1` instead of it when given).
send() {
    cp "$SCRIPT" "$BACK/update.sh"
    update start 0.40.2 "$SUM" "$(($(wc -c <"$C/new") / 1024))" || return 1
    until_state ready back || return 1
    [ "$(state)" = ready ] || return 0
    [ -e "$BIN" ] && there=yes || there=
    cat "${1:-$C/new}" >"$BIN.new.incoming" && mv -f "$BIN.new.incoming" "$BIN.new"
}
# The pretend programs are a few KB: the floor of the disk is made as small.
small_floor() {
    sed "s/^FLOOR_KB=.*/FLOOR_KB=1/" "$SCRIPT" >"$C/script"
    SCRIPT=$C/script
}
runs() { [ "$(cat "$C/running" 2>/dev/null)" = "$1" ]; }
old_back() { cmp -s "$C/old" "$BIN" && [ ! -L "$BIN" ] && [ -x "$BIN" ] && runs 0.38.0; }
nothing_left() {
    [ ! -e "$BIN.new" ] && [ ! -e "$BIN.new.incoming" ] && [ ! -e "$BIN.failed" ] && [ ! -L "$BIN.previous" ] &&
        [ ! -e "$BIN.previous" ] && [ ! -e "$DIR/updated" ] && [ ! -e "$BACK/duowave" ]
}
# shellcheck disable=SC2012 # files of ours, plain names
why() { echo "state «$(state)», runs $(cat "$C/running" 2>/dev/null), $(ls "$DIR/bin" | tr '\n' ' '), log: $(tr '\n' '|' <"$DIR/gateway/gateway.log" 2>/dev/null)"; }

# The look: names and numbers, nothing changed.
case_look() {
    fresh look
    cp "$SCRIPT" "$BACK/update.sh"
    echo 12345678 >"$BIN.previous"
    mkdir -p "$C/proc/asound/card0/pcm0p/sub0"
    echo "state: RUNNING" >"$C/proc/asound/card0/pcm0p/sub0/status"
    echo "PLUGINS_RESERVE_MB=30" >"$DIR/gateway/.env"
    found=$(update look | tr '\n' ' ')
    case "$found" in
        "machine=aarch64 service=yes managed=pc bin=$BIN ours=yes playing=yes old_kb="*" left_kb=1 free_kb=60000 available_kb=120000 reserve_kb=30720 ")
            [ ! -e "$C/service" ] && runs 0.38.0 && ok "the look names what there is and changes nothing" || fail "look" "$(why)"
            ;;
        *) fail "look" "$found" ;;
    esac
}

# Room on the disk for both: the old program stays in its place until the new one is whole.
case_beside() {
    fresh beside
    echo '{"version":"0.40.2"}' >"$DIR/trial-failed"
    send
    if until_state "done" back && [ "$(state)" = "done" ] && [ "$there" = yes ] && cmp -s "$C/new" "$BIN" && runs 0.40.2 &&
        nothing_left && [ ! -e "$DIR/trial-failed" ]; then
        ok "the new version runs, the copy and the marks are gone"
    else
        fail "beside" "$(why)"
    fi
}

# No room for both: the old one goes first, its copy in memory is the way back.
case_tight() {
    fresh tight
    echo 4 >"$C/disk"
    small_floor
    send
    if until_state "done" back && [ "$(state)" = "done" ] && [ -z "$there" ] && runs 0.40.2 && nothing_left; then
        ok "without room for both the old program goes before the new one comes"
    else
        fail "tight" "$(why)"
    fi
}

# The same, and the link broke: the old one is back from memory.
case_link() {
    fresh link
    echo 4 >"$C/disk"
    small_floor
    cp "$SCRIPT" "$BACK/update.sh"
    update start 0.40.2 "$SUM" 4
    until_state ready
    [ ! -e "$BIN" ] && gone=yes || gone=
    head -c 2000 "$C/new" >"$BIN.new.incoming"
    if until_state back lost && [ "$(state)" = "back link" ] && [ "$gone" = yes ] && old_back && nothing_left &&
        [ ! -e "$DIR/trial-failed" ]; then
        ok "a link that broke midway: the version before is back, the new one is not blamed"
    else
        fail "link" "$(why)"
    fi
}

# The computer says it cannot send: no waiting.
case_giveup() {
    fresh giveup
    cp "$SCRIPT" "$BACK/update.sh"
    update start 0.40.2 "$SUM" 4
    until_state ready
    : >"$BACK/give-up"
    until_state back && [ "$(state)" = "back link" ] && old_back && nothing_left && ok "the computer gave up: the version before runs" ||
        fail "give up" "$(why)"
}

# Not the program that was sent.
case_damaged() {
    fresh damaged
    head -c 3000 "$C/new" >"$C/cut"
    send "$C/cut"
    until_state back && [ "$(state)" = "back damaged" ] && old_back && nothing_left && [ ! -e "$DIR/trial-failed" ] &&
        ok "a program cut short never runs" || fail "damaged" "$(why)"
}

# It does not name its version.
case_wrong() {
    fresh wrong silent
    send
    until_state back && [ "$(state)" = "back wrong" ] && old_back && nothing_left &&
        grep -q '^{"version":"0.40.2","at":"20[0-9-]*T[0-9:]*Z","why":"crashed"}$' "$DIR/trial-failed" &&
        ok "a program that does not name its version is not started, and is remembered" || fail "wrong" "$(why)"
}

# It runs and does not answer.
case_hangs() {
    fresh hangs hangs
    send
    until_state back && [ "$(state)" = "back crashed" ] && old_back && nothing_left && [ -f "$DIR/trial-failed" ] &&
        ok "a version that does not answer gives way to the one before" || fail "hangs" "$(why)"
}

# It falls: the safety net takes the copy from memory, and the copy goes back onto the disk.
case_falls() {
    fresh falls falls
    send
    until_state back && [ "$(state)" = "back crashed" ] && old_back && nothing_left && [ -f "$DIR/trial-failed" ] &&
        ok "a version that falls: the safety net's copy goes back onto the disk" || fail "falls" "$(why)"
}

# It answers, then stops answering while it is watched.
case_later() {
    fresh later
    TRIAL=15
    send
    until_state trying
    rm -f "$C/running"
    TRIAL=
    until_state back && [ "$(state)" = "back crashed" ] && old_back && nothing_left &&
        ok "a version that goes silent while it is watched gives way too" || fail "later" "$(why)"
}

# Too little memory even with the gateway stopped, or too little disk: nothing but the stop happened.
case_short() {
    fresh memory
    echo "MemAvailable:     30000 kB" >"$C/proc/meminfo"
    send
    until_state back && [ "$(state)" = "back memory" ] && old_back && nothing_left && ok "too little memory: the version before starts again" ||
        fail "memory" "$(why)"
    fresh disk
    echo 100 >"$C/disk"
    cp "$SCRIPT" "$BACK/update.sh"
    update start 0.40.2 "$SUM" 90000
    until_state back && [ "$(state)" = "back disk" ] && old_back && nothing_left && ok "too little disk: the version before starts again" ||
        fail "disk" "$(why)"
}

# One at a time.
case_twice() {
    fresh twice
    cp "$SCRIPT" "$BACK/update.sh"
    update start 0.40.2 "$SUM" 4
    until_state ready
    update start 0.40.2 "$SUM" 4
    again=$?
    : >"$BACK/give-up"
    until_state back
    [ "$again" = 3 ] && old_back && ok "a second update while one goes is refused" || fail "twice" "exit $again; $(why)"
}

# The real service on the real /proc: a version that falls three times is the safety net's, no reboot.
case_service() {
    if [ -r /proc/self/cmdline ]; then
        PROC=/proc
        for how in runs falls; do
            fresh "service-$how" "$how"
            cp "$ROOT/station-client/gateway.sh" "$DIR/gateway.sh"
            echo '"uniProxyUrl" : "ws://127.0.0.1:8790/uni.ws"' >"$C/quasar.cfg"
            mkdir -p "$C/stub"
            printf '#!/bin/sh\necho reboot >>"%s"\n' "$C/reboots" >"$C/stub/reboot"
            chmod 755 "$C/stub/reboot"
            export DUOWAVE_CFG="$C/quasar.cfg" DUOWAVE_RESPAWN_PAUSE=0 DUOWAVE_START_WAIT_SECS=0 DUOWAVE_STOP_WAIT_SECS=2
            rm -f "$C/running"
            cp "$SCRIPT" "$BACK/update.sh"
            env DUOWAVE_DIR="$DIR" sh "$DIR/gateway.sh" start
            HEALTH=10
            send
            HEALTH=
            until_state "done" back
            if [ "$how" = runs ]; then
                [ "$(state)" = "done" ] && runs 0.40.2 && nothing_left && [ ! -e "$C/reboots" ] &&
                    ok "with the real service: the new version runs" || fail "service runs" "$(why)"
            else
                tries=0
                while ! runs 0.38.0 && [ "$tries" -lt 10 ]; do sleep 1 && tries=$((tries + 1)); done
                [ "$(state)" = "back crashed" ] && old_back && nothing_left && [ ! -e "$C/reboots" ] &&
                    ok "with the real service: a version that falls gives way, and the station does not reboot" ||
                    fail "service falls" "$(why)"
            fi
            env DUOWAVE_DIR="$DIR" sh "$DIR/gateway.sh" stop
        done
    fi
}

# Every case in its own folder and shell, all at once: most of their time is waiting.
CASES="look beside tight link giveup damaged wrong hangs falls later short twice service"
for name in $CASES; do
    ("case_$name") >"$WORK/said-$name" 2>&1 &
done
wait
for name in $CASES; do cat "$WORK/said-$name"; done
exit "$(cat "$WORK"/said-* | grep -c '^FAIL')"

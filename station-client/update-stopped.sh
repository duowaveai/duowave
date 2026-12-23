#!/bin/sh
# An update of the gateway on the station with that gateway stopped (docs/plans/station-update-low-memory.md, part 1):
# for a station whose gateway holds so much memory that it refuses its own update. The computer that updates the
# station sends this script over SSH, and it does every risky step here, on the station, away from that SSH session: a
# link that breaks or a computer that falls asleep still ends with a gateway that works.
#
#   sh -s look                                          what there is, one `name=value` a line; changes nothing
#   sh update.sh start <version> <sha256> <size, KB>    begins, detached; the computer then reads the `state` file
#
# The old program is copied into memory (/tmp) first: that copy is the way back. The computer writes the new one to
# `<program>.new` once the state says `ready`. The states, one line in /tmp/duowave-back/state:
#
#   stopping, ready, checking, starting    on the way
#   trying                                 the new version runs and answers; watched for two minutes more
#   done                                   it ran well, the copy is gone
#   returning <why>, back <why>            the version before is being put back, is back
#   lost <why>                             it could not be put back on the disk
#
# Why: memory, disk, link (the new program did not come), damaged, wrong (it does not run here or names another
# version), crashed (it started and fell, or did not answer).
#
# The database, the settings, .env and the voice's address are not touched, and nothing reboots.
DIR=${DUOWAVE_DIR:-/data/opt/duowave}
BACK=${DUOWAVE_BACK:-/tmp/duowave-back}
PROC=${DUOWAVE_PROC:-/proc}
DATA=$DIR/gateway
SERVICE=$DIR/gateway.sh
BIN=$(cat "$DIR/gateway-bin" 2>/dev/null)
NEW=$BIN.new
OLD=$BACK/duowave
# What the system and Alice keep while the copy lies in memory (PLUGINS_RESERVE_MB), and what stays free on the disk.
RESERVE_MB=$(sed -n 's/^PLUGINS_RESERVE_MB=\([0-9]*\).*/\1/p' "$DATA/.env" 2>/dev/null | tail -n 1)
RESERVE_KB=$((${RESERVE_MB:-40} * 1024))
FLOOR_KB=5120
# Seconds: the new program not growing any more, naming its version, answering after its start, watched after that,
# and silent while it is watched.
UPLOAD_WAIT=${DUOWAVE_UPLOAD_WAIT_SECS:-45}
ANSWER_WAIT=${DUOWAVE_ANSWER_SECS:-20}
HEALTH_WAIT=${DUOWAVE_HEALTH_WAIT_SECS:-60}
TRIAL=${DUOWAVE_TRIAL_SECS:-120}
SILENT=${DUOWAVE_SILENT_SECS:-30}

now() { date +%s; }
state() {
    printf '%s\n' "$*" >"$BACK/state.new" && mv -f "$BACK/state.new" "$BACK/state"
    [ -d "$DATA" ] && echo "update with the gateway stopped: $*" >>"$DATA/gateway.log"
}
# Bytes, by `ls`: asked every second of a file that grows, it must not read the file.
size() {
    # shellcheck disable=SC2012,SC2046 # one file of ours, its fields split on purpose
    set -- $(ls -ln "$1" 2>/dev/null)
    echo "${5:-0}"
}
kb() { echo $((($(size "$1") + 1023) / 1024)); }
sum() { sha256sum "$1" 2>/dev/null | cut -d' ' -f1; }
free_kb() {
    # shellcheck disable=SC2046 # the last line's fields, split on purpose
    set -- $(df -k "$DIR" 2>/dev/null | tail -n 1)
    echo "${4:-0}"
}
available_kb() { sed -n 's/^MemAvailable: *\([0-9]*\).*/\1/p' "$PROC/meminfo" 2>/dev/null; }

# An update by this script goes now.
going() {
    pid=$(cat "$BACK/pid" 2>/dev/null)
    case "$pid" in '' | *[!0-9]*) return 1 ;; esac
    kill -0 "$pid" 2>/dev/null
}

# The station plays something now: its sound card says so.
playing() {
    for status in "$PROC"/asound/card*/pcm*p/sub*/status; do
        [ -f "$status" ] && grep -q RUNNING "$status" 2>/dev/null && return 0
    done
    return 1
}

look() {
    echo "machine=$(uname -m)"
    [ -f "$SERVICE" ] && echo "service=yes"
    echo "managed=$(cat "$DIR/managed-by" 2>/dev/null)"
    echo "bin=$BIN"
    case "$BIN" in "$DIR"/*) [ -x "$BIN" ] && echo "ours=yes" ;; esac
    [ -f "$DIR/trying" ] && echo "trying=yes"
    going && echo "going=yes"
    playing && echo "playing=yes"
    echo "old_kb=$(kb "$BIN")"
    # What this update removes by itself: the version before this one and what a broken update left.
    left=0
    for file in "$BIN.previous" "$BIN.failed" "$NEW" "$NEW.incoming"; do
        [ -L "$file" ] || left=$((left + $(kb "$file")))
    done
    echo "left_kb=$left"
    echo "free_kb=$(free_kb)"
    echo "available_kb=$(available_kb)"
    echo "reserve_kb=$RESERVE_KB"
}

port() {
    value=$(sed -n 's/^PORT=\([0-9]*\).*/\1/p' "$DATA/.env" 2>/dev/null | tail -n 1)
    echo "${value:-8790}"
}

# The gateway of this version answers — not the one before it, whose /health may name this version as one that failed.
answers() {
    if [ -n "${DUOWAVE_HEALTH_CMD:-}" ]; then
        said=$(sh -c "$DUOWAVE_HEALTH_CMD" 2>/dev/null)
    else
        said=$(wget -q -T 5 -O - "http://127.0.0.1:$(port)/health" 2>/dev/null)
    fi
    printf '%s' "$said" | grep -q "\"build\" *: *{[^}]*\"version\" *: *\"$1\""
}

# The files of the new program and of earlier updates go. A write the computer left hanging keeps its room on the disk
# until its shell ends, unless the file is cut short first.
clear_new() {
    [ -f "$NEW.incoming" ] && : >"$NEW.incoming"
    rm -f "$NEW.incoming" "$NEW"
}

# The new program comes from the computer: until it is there whole, stops growing, or the computer says it cannot.
wait_program() {
    had=0
    since=$(now)
    while [ ! -f "$NEW" ]; do
        [ -f "$BACK/give-up" ] && return 1
        sleep 1
        has=$(size "$NEW.incoming")
        if [ "$has" -gt "$had" ]; then
            had=$has
            since=$(now)
        fi
        [ $(($(now) - since)) -lt "$UPLOAD_WAIT" ] || [ -f "$NEW" ] || return 1
    done
}

# It runs on this machine and names the version asked for.
names_version() {
    "$NEW" version </dev/null >"$BACK/said" 2>/dev/null &
    asked=$!
    since=$(now)
    while kill -0 "$asked" 2>/dev/null; do
        if [ $(($(now) - since)) -ge "$ANSWER_WAIT" ]; then
            kill -9 "$asked" 2>/dev/null
            return 1
        fi
        sleep 1
    done
    # shellcheck disable=SC2013 # words, not lines
    for word in $(cat "$BACK/said"); do
        [ "${word#v}" = "$1" ] && return 0
    done
    return 1
}

# The version before is back: on the disk from its copy, and running. The new version that fell leaves the mark the
# computer reads in /health (`trialFailed`): it does not send that version by itself again.
back() {
    why=$1
    version=$2
    state "returning $why"
    sh "$SERVICE" stop
    clear_new
    rm -f "$BIN.failed" "$BIN.previous" "$DIR/updated" "$DIR/crashes" "$DIR/hangs"
    kept=yes
    if [ -f "$OLD" ] && { [ -L "$BIN" ] || [ "$(sum "$BIN")" != "$OLD_SUM" ]; }; then
        rm -f "$BIN"
        if cp "$OLD" "$NEW" && [ "$(sum "$NEW")" = "$OLD_SUM" ] && chmod 755 "$NEW" && mv -f "$NEW" "$BIN"; then
            sync
        else
            # No room for it on the disk: it runs from memory until the station restarts.
            rm -f "$NEW"
            ln -s "$OLD" "$BIN"
            kept=
        fi
    fi
    case "$why" in
        crashed | wrong)
            printf '{"version":"%s","at":"%s","why":"crashed"}\n' "$version" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
                >"$DIR/trial-failed"
            ;;
    esac
    sh "$SERVICE" start
    if [ -n "$kept" ]; then
        rm -f "$OLD"
        state "back $why"
    else
        state "lost $why"
    fi
}

run() {
    version=$1
    wanted=$2
    new_kb=$3
    echo $$ >"$BACK/pid"
    OLD_SUM=$(sum "$BIN")
    sh "$SERVICE" stop
    rm -f "$BIN.failed" "$BIN.previous" "$DIR/updated" "$DIR/crashes" "$DIR/hangs"
    clear_new
    if [ "$(available_kb)" -lt $(($(kb "$BIN") + RESERVE_KB)) ]; then
        back memory "$version"
        return
    fi
    if ! cp "$BIN" "$OLD" || [ "$(sum "$OLD")" != "$OLD_SUM" ] || ! chmod 755 "$OLD"; then
        rm -f "$OLD"
        back memory "$version"
        return
    fi
    free=$(free_kb)
    if [ "$free" -lt $((new_kb + 1024)) ]; then
        # No room for both: the old one goes from the disk before the new one comes. Until that one is whole a power
        # cut leaves no program there, and the station starts as the usual Alice.
        if [ $((free + $(kb "$BIN"))) -lt $((new_kb + FLOOR_KB)) ]; then
            back disk "$version"
            return
        fi
        rm -f "$BIN"
        sync
    fi
    state ready
    if ! wait_program; then
        back link "$version"
        return
    fi
    state checking
    if [ "$(sum "$NEW")" != "$wanted" ]; then
        back damaged "$version"
        return
    fi
    chmod 755 "$NEW"
    if ! names_version "$version"; then
        back wrong "$version"
        return
    fi
    mv -f "$NEW" "$BIN"
    # gateway.sh's safety net finds the copy as the version before: a new one that falls three times gives way to it,
    # and the station does not reboot to the usual Alice for it.
    ln -s "$OLD" "$BIN.previous"
    printf '%s\n' "$version" >"$DIR/updated"
    sync
    state starting
    sh "$SERVICE" start
    since=$(now)
    until answers "$version"; do
        if [ -L "$BIN" ] || [ $(($(now) - since)) -ge "$HEALTH_WAIT" ]; then
            back crashed "$version"
            return
        fi
        sleep 1
    done
    rm -f "$DIR/trial-failed"
    state trying
    began=$(now)
    seen=$began
    while [ $(($(now) - began)) -lt "$TRIAL" ]; do
        sleep "${DUOWAVE_LOOK_SECS:-5}"
        # The safety net took the copy: the new version fell three times.
        if [ ! -L "$BIN" ] && answers "$version"; then
            seen=$(now)
        elif [ -L "$BIN" ] || [ $(($(now) - seen)) -ge "$SILENT" ]; then
            back crashed "$version"
            return
        fi
    done
    [ -L "$BIN.previous" ] && rm -f "$BIN.previous"
    rm -f "$DIR/updated" "$OLD"
    state "done"
}

case "${1:-}" in
    look) look ;;
    start)
        [ $# -eq 4 ] || exit 2
        [ -f "$SERVICE" ] && [ -x "$BIN" ] || exit 2
        going && exit 3
        rm -f "$OLD" "$BACK/give-up" "$BACK/said"
        state stopping
        # A session of its own, none of the caller's input or output: the SSH command ends at once, and the end of
        # that session does not end this (gateway.sh `detached`).
        if command -v setsid >/dev/null 2>&1; then
            setsid sh "$0" run "$2" "$3" "$4" </dev/null >/dev/null 2>&1 &
        else
            sh "$0" run "$2" "$3" "$4" </dev/null >/dev/null 2>&1 &
        fi
        echo $! >"$BACK/pid"
        ;;
    run) run "$2" "$3" "$4" ;;
    *) exit 2 ;;
esac
exit 0

#!/usr/bin/env bash
# Inside the container (run.sh): the desktop, then the tests on it. `DEXTER` is the pinned commit of Dexter for the
# door's test, or nothing for the reading's.
set -euo pipefail
export DISPLAY=:1 XDG_SESSION_TYPE=x11 XDG_RUNTIME_DIR=/tmp/run LANG=C.UTF-8
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus
mkdir -m 700 "$XDG_RUNTIME_DIR"
dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork
Xvfb :1 -screen 0 1600x1000x24 >/tmp/xvfb.log 2>&1 &
until xdotool getmouselocation >/dev/null 2>&1; do sleep 0.1; done
openbox >/tmp/openbox.log 2>&1 &

if [ -z "$DEXTER" ]; then
  exec /tests --ignored --nocapture
fi

# DuoWave's installer brings Dexter's client.
export TOUCH_DIR=$HOME/touch TOUCH_SERVER=ws://127.0.0.1:8799
/tests the_client_comes_by_its_pins --ignored --nocapture
"$TOUCH_DIR/env-mcp-${DEXTER:0:12}/bin/python" /box/model.py 8799 >/tmp/model.log 2>&1 &
exec /tests dexters_client_presses_nothing_the_door_holds --ignored --nocapture

#!/bin/sh
# Tells DuoWave on this computer what the session does, and prints its answer. Without DuoWave it says nothing.
curl -sf -m "${1:-5}" -K "$(dirname "$0")/hook.conf" --data-binary @- 2>/dev/null
exit 0

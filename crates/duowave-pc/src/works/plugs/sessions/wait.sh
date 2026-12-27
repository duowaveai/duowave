#!/bin/sh
# Waits for your words to this session sent through DuoWave: they wake it when its turn is over. It ends with the
# session, and asks nobody while DuoWave is not running.
input=$(cat)
while kill -0 "$PPID" 2>/dev/null; do
  words=$(printf '%s' "$input" | curl -sf -m 600 -K "$(dirname "$0")/wait.conf" --data-binary @- 2>/dev/null)
  case $? in
    0)
      case "$words" in
        again) ;;
        "") exit 0 ;;
        *) printf '%s\n' "$words" >&2; exit 2 ;;
      esac
      ;;
    22) exit 0 ;;
    *) sleep 15 ;;
  esac
done
exit 0

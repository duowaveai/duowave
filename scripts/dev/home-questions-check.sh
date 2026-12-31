#!/bin/sh
# A help for the hand checks of docs/plans/home-questions-checks.md, on a trial home only.
#
#   scripts/dev/home-questions-check.sh again <home>   every work folder is «found, not asked about yet» once more
#   scripts/dev/home-questions-check.sh ask <home>     the same, and the home asks each time, whatever was said before
#   scripts/dev/home-questions-check.sh show <home>    the model's check of `answered`, and the home's last questions
#
# <home> is the trial home's data folder (test-builds/…-data). DuoWave asks about a found folder once, so without `again`
# every check would need a new folder. `ask` is for checks of the question itself: it turns off the reading of what the
# person said before, and `again` turns it on. Both want the trial app closed: it keeps its settings in memory.
set -eu
what=${1:-}
home=${2:-}
db="$home/state/duowave.sqlite"
case "$home" in
"" | *"app.duowave.desktop"*)
    echo "give the data folder of a trial home, never the installed app's" >&2
    exit 2
    ;;
esac
[ -f "$db" ] || {
    echo "no database here: $db" >&2
    exit 2
}
case "$what" in
again | ask)
    if lsof -t -- "$db" >/dev/null 2>&1; then
        echo "this home is open: quit DuoWave first" >&2
        exit 1
    fi
    reading="json_remove(value, '\$.seat.answered')"
    if [ "$what" = ask ]; then
        reading="json_set(value, '\$.seat.answered', 'off'), is_default = 0"
    fi
    sqlite3 "$db" "
        UPDATE settings SET value = (
            SELECT json_group_array(json_set(folder.value, '\$.found', json('true'), '\$.hidden', json('false')))
            FROM json_each(settings.value) AS folder
        ) WHERE key = 'work_folders' AND json_array_length(value) > 0;
        UPDATE settings SET value = $reading WHERE key = 'sense.models';
        SELECT 'folders to ask about: ' || coalesce((SELECT json_array_length(value) FROM settings WHERE key = 'work_folders'), 0);
        SELECT iif(coalesce((SELECT json_extract(value, '\$.seat.answered') FROM settings WHERE key = 'sense.models'), '') = 'off',
            'the home asks each time', 'what was said before counts as an answer');"
    ;;
show)
    sqlite3 -readonly "$db" "
        SELECT 'the model''s check: ' || coalesce((
            SELECT json_extract(data, '\$.model') || ', ' || json_extract(data, '\$.lang') || ', ' ||
                json_extract(data, '\$.right') || ' of ' || json_extract(data, '\$.total') ||
                iif(json_extract(data, '\$.passed'), ', passed', ', NOT passed: the home asks every time')
            FROM course_events WHERE kind = 'sense.check' AND json_extract(data, '\$.kind') = 'answered'
            ORDER BY id DESC LIMIT 1), 'not run yet');
        SELECT 'the last questions of the home (by: words = read from what was said, person = asked, nobody):';
        SELECT '  ' || strftime('%H:%M:%S', at / 1000, 'unixepoch', 'localtime') || '  by ' || json_extract(data, '\$.by') ||
            '  -> ' || coalesce(json_extract(data, '\$.answer'), '-') || '  | ' || text
        FROM course_events WHERE kind = 'home.asked' ORDER BY id DESC LIMIT 10;
        SELECT 'the last readings of the model (shadow = its check has not passed):';
        SELECT '  ' || strftime('%H:%M:%S', at / 1000, 'unixepoch', 'localtime') || '  ' || coalesce(pick, 'no answer') ||
            '  ' || coalesce(round(p, 2), '-') || '  ' || coalesce(ms, '-') || ' ms' || iif(shadow, '  shadow', '')
        FROM sense_journal WHERE kind = 'answered' ORDER BY id DESC LIMIT 10;"
    ;;
*)
    sed -n '2,11s/^# \{0,1\}//p' "$0"
    exit 2
    ;;
esac

#!/bin/sh
# The hearing core and the apps' cores stand without DuoWave: the dictation and call-notes programs take them from
# the public repository by tag (docs/plans/hearing-core-and-apps.md). Their dependency trees, every feature and every
# platform, hold no DuoWave floor (duowave-base, duowave-voice…) and not the gateway (duowave): only the cores
# themselves. Dev-dependencies are left out, as the programs never build them.
#
#   scripts/check-core-deps.sh          from anywhere in the repository; exit 1 when a core takes a floor
#   scripts/check-core-deps.sh <tree>   the same in another copy of it: the public tree (release/check-cores.sh)
set -eu
cd "${1:-$(git rev-parse --show-toplevel)}"

CORES="duowave-hearing duowave-capture duowave-dictation duowave-meetings"
failed=0
for core in $CORES; do
    [ -f "crates/$core/Cargo.toml" ] || continue
    names=$(cargo tree -p "$core" --all-features --target all -e normal,build --prefix none --format '{p}' \
        | awk '{print $1}' | sort -u)
    wrong=
    for name in $names; do
        case "$name" in
            duowave | duowave-*)
                case " $CORES " in
                    *" $name "*) ;;
                    *) wrong="$wrong $name" ;;
                esac
                ;;
        esac
    done
    if [ -n "$wrong" ]; then
        echo "$core takes DuoWave's own:$wrong" >&2
        failed=1
    else
        echo "$core: no DuoWave floor inside"
    fi
done
exit $failed

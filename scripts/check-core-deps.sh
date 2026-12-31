#!/bin/sh
# The hearing core, the speech core and the apps' cores stand without DuoWave: other programs, the dictation and
# call-notes ones among them, take them from the public repository by tag (docs/plans/hearing-core-and-apps.md,
# docs/plans/voice-engine.md). Their dependency trees, every feature and every
# platform, hold no DuoWave floor (duowave-base, duowave-voice…) and not the gateway (duowave): only the cores
# themselves. Dev-dependencies are left out, as the programs never build them.
#
# And the wall of the voice engine (docs/plans/voice-engine.md): the voice channel, duowave-ears, stands without
# Thinking, its tests too.
#
#   scripts/check-core-deps.sh          from anywhere in the repository; exit 1 when a core takes a floor, or the
#                                       channel takes Thinking
#   scripts/check-core-deps.sh <tree>   the same in another copy of it: the public tree (release/check-cores.sh)
set -eu
cd "${1:-$(git rev-parse --show-toplevel)}"

CORES="duowave-hearing duowave-speech duowave-capture duowave-dictation duowave-meetings"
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

# Every crate above the wall stands on duowave-brain, so its name alone tells.
if [ -f crates/duowave-ears/Cargo.toml ]; then
    tree=$(cargo tree -p duowave-ears --all-features --target all --prefix none --format '{p}')
    if echo "$tree" | grep -q '^duowave-brain '; then
        echo "duowave-ears takes duowave-brain: the channel is given what it needs at its start (channel::Deps)" >&2
        failed=1
    else
        echo "duowave-ears: no Thinking inside"
    fi
fi
exit $failed

#!/bin/sh
# The AppArmor profile is put in place only where AppArmor knows `userns` (4.0, Ubuntu 24.04 and newer): an older one
# neither needs it nor can read it, and would fail at every start of the computer.
set -e
if [ "$1" = configure ] && [ -e /etc/apparmor.d/abi/4.0 ]; then
    cp /usr/share/duowave/apparmor-duowave-desktop /etc/apparmor.d/duowave-desktop
    chmod 644 /etc/apparmor.d/duowave-desktop
    # In a container or with AppArmor off there is nothing to load it into: it is read at the next start.
    if command -v apparmor_parser > /dev/null 2>&1; then
        apparmor_parser -r -T -W /etc/apparmor.d/duowave-desktop 2> /dev/null || true
    fi
fi
exit 0

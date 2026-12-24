#!/bin/sh
# The profile goes with the program (postinst.sh puts it in place).
set -e
if [ "$1" = remove ] || [ "$1" = purge ]; then
    if [ -e /etc/apparmor.d/duowave-desktop ]; then
        if command -v apparmor_parser > /dev/null 2>&1; then
            apparmor_parser -R /etc/apparmor.d/duowave-desktop 2> /dev/null || true
        fi
        rm -f /etc/apparmor.d/duowave-desktop
    fi
fi
exit 0
